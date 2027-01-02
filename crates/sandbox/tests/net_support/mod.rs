//! A local TLS server, a scripted resolver, and the engine driven as this
//! crate drives it, for the tests that pin what the engine enforces.

// Each test binary compiles this module and uses only part of it.
#![allow(dead_code)]

use std::collections::{HashMap, VecDeque};
use std::io::Write as _;
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::path::Path;
use std::sync::{Arc, LazyLock, Mutex};
use std::time::Duration;

use assistant_sandbox::{embedded_runtime, extract_runtime};
use async_trait::async_trait;
use eryx::callback_handler::run_net_handler;
use eryx::{
    ConnectionManager, Credential, ErrorKind, NetConfig, PrecompiledArtifact, Resolver, Sandbox,
    SecretConfig,
};
use flate2::Compression;
use flate2::write::GzEncoder;
use rcgen::{BasicConstraints, CertificateParams, IsCa, Issuer, KeyPair};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::mpsc;
use tokio_rustls::TlsAcceptor;
use tokio_rustls::rustls::ServerConfig;
use tokio_rustls::rustls::pki_types::{PrivateKeyDer, PrivatePkcs8KeyDer};

pub const API: &str = "api.example.test";
pub const OTHER: &str = "other.example.test";

/// Stands in for a public address: tests allow it by network, so the server
/// on it is reachable without the opt-in for private addresses.
pub const PUBLIC: IpAddr = IpAddr::V4(Ipv4Addr::LOCALHOST);

// -- Server --

struct Authority {
    ca: Vec<u8>,
    acceptor: TlsAcceptor,
}

fn authority() -> Authority {
    let ca_key = KeyPair::generate().expect("a key");
    let mut ca = CertificateParams::new(Vec::new()).expect("CA parameters");
    ca.is_ca = IsCa::Ca(BasicConstraints::Unconstrained);
    let ca_cert = ca.self_signed(&ca_key).expect("a CA certificate");
    let issuer = Issuer::new(ca, ca_key);

    let key = KeyPair::generate().expect("a key");
    let names = [API, OTHER, "localhost", "127.0.0.1"].map(String::from);
    let leaf = CertificateParams::new(names.to_vec())
        .expect("leaf parameters")
        .signed_by(&key, &issuer)
        .expect("a server certificate");
    let config = ServerConfig::builder()
        .with_no_client_auth()
        .with_single_cert(
            vec![leaf.der().clone()],
            PrivateKeyDer::Pkcs8(PrivatePkcs8KeyDer::from(key.serialize_der())),
        )
        .expect("a server configuration");
    Authority {
        ca: ca_cert.der().to_vec(),
        acceptor: TlsAcceptor::from(Arc::new(config)),
    }
}

#[derive(Default)]
struct Seen {
    peers: Mutex<Vec<SocketAddr>>,
    received: Mutex<Vec<Received>>,
}

/// What reached the server on one connection.
#[derive(Clone, Debug)]
pub struct Received {
    /// The name the TLS client asked for.
    pub server_name: Option<String>,
    /// Every byte of the request, or of whatever else was sent.
    pub bytes: String,
}

pub struct Server {
    pub port: u16,
    /// The authority that signed the server's certificate.
    pub ca: Vec<u8>,
    seen: Arc<Seen>,
}

impl Server {
    pub async fn https() -> Self {
        Self::start(true).await
    }

    pub async fn http() -> Self {
        Self::start(false).await
    }

    async fn start(tls: bool) -> Self {
        let authority = authority();
        let listener = TcpListener::bind((PUBLIC, 0)).await.expect("a port");
        let port = listener.local_addr().expect("an address").port();
        let seen = Arc::new(Seen::default());
        let record = seen.clone();
        let acceptor = tls.then_some(authority.acceptor);
        tokio::spawn(async move {
            while let Ok((stream, peer)) = listener.accept().await {
                record.peers.lock().expect("no panic").push(peer);
                let record = record.clone();
                let acceptor = acceptor.clone();
                tokio::spawn(async move {
                    match acceptor {
                        Some(acceptor) => {
                            if let Ok(stream) = acceptor.accept(stream).await {
                                let name = stream.get_ref().1.server_name().map(String::from);
                                serve(stream, name, &record).await;
                            }
                        }
                        None => serve(stream, None, &record).await,
                    }
                });
            }
        });
        Self {
            port,
            ca: authority.ca,
            seen,
        }
    }

    /// How many connections were made so far.
    pub async fn connections(&self) -> usize {
        // Accepted in order, so once this one is seen, all earlier ones are.
        let sentinel = TcpStream::connect((PUBLIC, self.port))
            .await
            .expect("the server listens");
        let own = sentinel.local_addr().expect("an address");
        for _ in 0..500 {
            let at = self
                .seen
                .peers
                .lock()
                .expect("no panic")
                .iter()
                .position(|peer| *peer == own);
            if let Some(before) = at {
                self.seen.peers.lock().expect("no panic").remove(before);
                return before;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        panic!("the server did not accept");
    }

    /// What was received, once every connection has been read.
    pub async fn received(&self) -> Vec<Received> {
        let connections = self.connections().await;
        for _ in 0..100 {
            if self.seen.received.lock().expect("no panic").len() >= connections {
                break;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        self.seen.received.lock().expect("no panic").clone()
    }

    /// Everything received, as one text.
    pub async fn text(&self) -> String {
        self.received().await.into_iter().map(|r| r.bytes).collect()
    }
}

/// Reads and answers requests until the client closes, asks to, or pauses.
async fn serve<S: AsyncRead + AsyncWrite + Unpin>(
    mut stream: S,
    server_name: Option<String>,
    seen: &Seen,
) {
    let mut bytes = Vec::new();
    let mut chunk = [0u8; 4096];
    let record = |bytes: &[u8]| {
        seen.received.lock().expect("no panic").push(Received {
            server_name: server_name.clone(),
            bytes: String::from_utf8_lossy(bytes).into_owned(),
        });
    };
    loop {
        while let Some(end) = request_end(&bytes) {
            let request = String::from_utf8_lossy(&bytes[..end]).into_owned();
            record(&bytes[..end]);
            bytes.drain(..end);
            let last = header(&request, "connection").is_some_and(|v| v == "close");
            if stream.write_all(&respond(&request)).await.is_err() || last {
                let _ = stream.shutdown().await;
                return;
            }
        }
        match tokio::time::timeout(Duration::from_secs(10), stream.read(&mut chunk)).await {
            Ok(Ok(n)) if n > 0 => bytes.extend_from_slice(&chunk[..n]),
            _ => break,
        }
    }
    if !bytes.is_empty() {
        record(&bytes);
    }
}

/// Where the request in `bytes` ends, by its headers and `Content-Length`.
fn request_end(bytes: &[u8]) -> Option<usize> {
    let head = bytes.windows(4).position(|w| w == b"\r\n\r\n")? + 4;
    let text = String::from_utf8_lossy(&bytes[..head]);
    let length = header(&text, "content-length")
        .and_then(|v| v.parse::<usize>().ok())
        .unwrap_or(0);
    (bytes.len() >= head + length).then_some(head + length)
}

fn header<'a>(head: &'a str, name: &str) -> Option<&'a str> {
    head.lines().find_map(|line| {
        let (key, value) = line.split_once(':')?;
        key.eq_ignore_ascii_case(name).then(|| value.trim())
    })
}

/// The path decides: `/echo*` sends the request back, `/redirect?to=` points
/// elsewhere, anything else answers `ok`.
fn respond(request: &str) -> Vec<u8> {
    let target = request.split(' ').nth(1).unwrap_or_default();
    if let Some((_, location)) = target.split_once("/redirect?to=") {
        return format!("HTTP/1.1 302 Found\r\nLocation: {location}\r\nContent-Length: 0\r\n\r\n")
            .into_bytes();
    }
    let mut extra = String::new();
    let mut body = b"ok".to_vec();
    if target.starts_with("/echo") {
        body = request.as_bytes().to_vec();
        let asked = header(request, "accept-encoding").is_some_and(|v| v.contains("gzip"));
        if target.starts_with("/echo-gzip-always") || (target.starts_with("/echo-gzip") && asked) {
            let mut encoder = GzEncoder::new(Vec::new(), Compression::default());
            encoder.write_all(&body).expect("memory");
            body = encoder.finish().expect("memory");
            extra = "Content-Encoding: gzip\r\n".into();
        }
        if target.starts_with("/echo-header") {
            let auth = header(request, "authorization").unwrap_or_default();
            extra = format!("X-Echo: {auth}\r\n");
        }
    }
    let head = format!(
        "HTTP/1.1 200 OK\r\n{extra}Content-Length: {}\r\n\r\n",
        body.len()
    );
    [head.into_bytes(), body].concat()
}

// -- Resolver --

/// Answers from a table, and records what was asked. Numeric hosts go to the
/// system resolver, which reads them without a lookup. Nothing else resolves.
#[derive(Debug, Default)]
pub struct Names {
    table: Mutex<HashMap<String, VecDeque<Vec<IpAddr>>>>,
    asked: Mutex<Vec<String>>,
}

impl Names {
    /// Every name in `names` at the server's address.
    pub fn public(names: &[&str]) -> Arc<Self> {
        let this = Arc::new(Self::default());
        for name in names {
            this.answer(name, &[PUBLIC]);
        }
        this
    }

    /// One more answer for `name`. The last one repeats.
    pub fn answer(&self, name: &str, addresses: &[IpAddr]) {
        self.table
            .lock()
            .expect("no panic")
            .entry(name.to_string())
            .or_default()
            .push_back(addresses.to_vec());
    }

    pub fn asked(&self) -> Vec<String> {
        self.asked.lock().expect("no panic").clone()
    }
}

#[async_trait]
impl assistant_sandbox::NameResolver for Names {
    async fn resolve(&self, host: &str, port: u16) -> std::io::Result<Vec<SocketAddr>> {
        Resolver::resolve(self, host, port).await
    }
}

#[async_trait]
impl Resolver for Names {
    async fn resolve(&self, host: &str, port: u16) -> std::io::Result<Vec<SocketAddr>> {
        self.asked.lock().expect("no panic").push(host.to_string());
        let answer = self
            .table
            .lock()
            .expect("no panic")
            .get_mut(&host.to_ascii_lowercase().trim_end_matches('.').to_string())
            .and_then(|answers| {
                if answers.len() > 1 {
                    answers.pop_front()
                } else {
                    answers.front().cloned()
                }
            });
        if let Some(addresses) = answer {
            return Ok(addresses
                .into_iter()
                .map(|ip| SocketAddr::new(ip, port))
                .collect());
        }
        let numeric = host
            .bytes()
            .all(|b| b.is_ascii_hexdigit() || matches!(b, b'.' | b':' | b'x' | b'[' | b']'))
            && host.bytes().any(|b| b.is_ascii_digit());
        if numeric {
            let bare = host.trim_start_matches('[').trim_end_matches(']');
            return Ok(tokio::net::lookup_host((bare, port)).await?.collect());
        }
        Err(std::io::ErrorKind::NotFound.into())
    }
}

/// The policy the tests start from: nothing listed, the server's address
/// counts as public, and the server's authority is trusted.
///
/// The default `blocked_hosts` are patterns over host names. The listed hosts
/// and the address check decide instead.
pub fn policy(server: &Server, names: &Arc<Names>) -> NetConfig {
    NetConfig::default()
        .with_blocked_hosts(Vec::<String>::new())
        .allow_network("127.0.0.1/32".parse().expect("a network"))
        .with_connect_timeout(Duration::from_secs(5))
        .with_io_timeout(Duration::from_secs(5))
        .with_root_cert(server.ca.clone())
        .with_resolver(names.clone())
}

// -- Engine --

/// `None` when this build embeds no runtime.
fn engine() -> Option<&'static Sandbox> {
    static ENGINE: LazyLock<Option<Sandbox>> = LazyLock::new(|| {
        let archive = embedded_runtime()?;
        let root = Path::new(env!("CARGO_TARGET_TMPDIR")).join("sandbox-install");
        let files = extract_runtime(archive, &root).expect("the runtime extracts");
        let runtime = std::fs::File::open(&files.runtime).expect("the runtime");
        let length = runtime.metadata().expect("its size").len();
        // SAFETY: `extract_runtime` has just compared the file with the
        // runtime built into this binary.
        let artifact = unsafe { PrecompiledArtifact::from_file(runtime, length) }.expect("loads");
        // SAFETY: as above.
        let builder = unsafe { Sandbox::builder().with_precompiled_artifact(artifact) };
        Some(
            builder
                .with_python_stdlib(&files.stdlib)
                .with_site_packages(&files.site_packages)
                .build()
                .expect("the engine starts"),
        )
    });
    if ENGINE.is_none() {
        // Written to the handle, which the test harness does not capture.
        let _ = writeln!(
            std::io::stderr(),
            "SKIPPED: no sandbox runtime. Run `make sandbox-runtime` to run these tests."
        );
    }
    ENGINE.as_ref()
}

pub fn available() -> bool {
    engine().is_some()
}

/// One script's network.
pub struct Network {
    pub config: NetConfig,
    pub secrets: HashMap<String, SecretConfig>,
    pub credentials: Vec<Credential>,
}

impl Network {
    pub fn new(config: NetConfig) -> Self {
        Self {
            config,
            secrets: HashMap::new(),
            credentials: Vec::new(),
        }
    }

    pub fn secret(mut self, name: &str, secret: SecretConfig) -> Self {
        self.secrets.insert(name.to_string(), secret);
        self
    }
}

/// `attempt(label, call)` prints what `call` returns, or what it raises.
const HELPERS: &str = r#"
def attempt(label, call):
    try:
        print(label, "->", call())
    except BaseException as error:
        print(label, "!!", type(error).__name__, error)
"#;

/// Everything the script printed, exactly as the engine returns it.
pub async fn script(network: Network, code: &str) -> String {
    let sandbox = engine().expect("tests check `available` first");
    let mut preamble = format!("{}\nimport os\n", sandbox.preamble());
    for (name, secret) in &network.secrets {
        preamble.push_str(&format!(
            "os.environ['{name}'] = '{}'\n",
            secret.placeholder()
        ));
    }
    preamble.push_str(HELPERS);
    let manager = ConnectionManager::new(network.config, network.secrets)
        .and_then(|m| m.with_credentials(network.credentials))
        .expect("a valid network configuration");
    let (requests, receiver) = mpsc::channel(32);
    let handler = tokio::spawn(run_net_handler(receiver, manager));
    let done = sandbox
        .executor()
        .execute(code)
        .with_preamble(preamble.as_str())
        .with_network(requests)
        .run()
        .await;
    handler.await.expect("the network handler ends");
    match done {
        Ok(done) => done.stdout_text(),
        Err(error) => match error.into_kind() {
            ErrorKind::ScriptFailed {
                message, stdout, ..
            } => format!("{}{message}", String::from_utf8_lossy(&stdout)),
            other => panic!("the engine failed: {other}"),
        },
    }
}

/// The line `attempt` printed for `label`.
#[track_caller]
pub fn line<'a>(output: &'a str, label: &str) -> &'a str {
    output
        .lines()
        .find(|line| {
            line.strip_prefix(label)
                .is_some_and(|rest| rest.starts_with(" ->") || rest.starts_with(" !!"))
        })
        .unwrap_or_else(|| panic!("no line {label:?} in:\n{output}"))
}
