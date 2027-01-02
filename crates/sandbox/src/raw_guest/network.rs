//! The network handler, asked in orders no Python module would ask in.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use assistant_core::types::sandbox_network::{OrgSandboxConfig, SandboxNetworkConfig};
use assistant_core::{CodeLanguage, CodeRequest};
use rcgen::{BasicConstraints, CertificateParams, IsCa, Issuer, KeyPair};
use tokio::io::{AsyncRead, AsyncReadExt};
use tokio::net::TcpListener;
use tokio_rustls::TlsAcceptor;
use tokio_rustls::rustls::ServerConfig;
use tokio_rustls::rustls::pki_types::{PrivateKeyDer, PrivatePkcs8KeyDer};

use super::{printed, sandbox};
use crate::NetworkEnvironment;

/// The request the guest writes, in bytes.
const REQUEST: usize = 35;

/// A listener on 127.0.0.1 that records what each connection sends.
struct Server {
    port: u16,
    ca: Vec<u8>,
    received: Arc<Mutex<Vec<u8>>>,
}

impl Server {
    async fn start(tls: bool) -> Self {
        let ca_key = KeyPair::generate().unwrap();
        let mut ca = CertificateParams::new(Vec::new()).unwrap();
        ca.is_ca = IsCa::Ca(BasicConstraints::Unconstrained);
        let ca_certificate = ca.self_signed(&ca_key).unwrap().der().to_vec();
        let key = KeyPair::generate().unwrap();
        let leaf = CertificateParams::new(vec!["127.0.0.1".to_string()])
            .unwrap()
            .signed_by(&key, &Issuer::new(ca, ca_key))
            .unwrap();
        let config = ServerConfig::builder()
            .with_no_client_auth()
            .with_single_cert(
                vec![leaf.der().clone()],
                PrivateKeyDer::Pkcs8(PrivatePkcs8KeyDer::from(key.serialize_der())),
            )
            .unwrap();
        let acceptor = tls.then(|| TlsAcceptor::from(Arc::new(config)));

        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let received = Arc::new(Mutex::new(Vec::new()));
        let record = received.clone();
        tokio::spawn(async move {
            while let Ok((stream, _)) = listener.accept().await {
                let record = record.clone();
                let acceptor = acceptor.clone();
                tokio::spawn(async move {
                    match acceptor {
                        Some(acceptor) => {
                            if let Ok(stream) = acceptor.accept(stream).await {
                                read(stream, &record).await;
                            }
                        }
                        None => read(stream, &record).await,
                    }
                });
            }
        });
        Self {
            port,
            ca: ca_certificate,
            received,
        }
    }

    /// How many bytes arrived. Waits for the `expected` ones, or for a moment
    /// when none are.
    async fn received(&self, expected: usize) -> usize {
        let tries = if expected > 0 { 500 } else { 25 };
        for _ in 0..tries {
            if expected > 0 && self.received.lock().unwrap().len() >= expected {
                break;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        self.received.lock().unwrap().len()
    }
}

async fn read(mut stream: impl AsyncRead + Unpin, record: &Mutex<Vec<u8>>) {
    let mut chunk = [0; 1024];
    while let Ok(n @ 1..) = stream.read(&mut chunk).await {
        record.lock().unwrap().extend_from_slice(&chunk[..n]);
    }
}

/// 127.0.0.1, private, with `port` under the key `ports`.
fn listed_for(ports: &str, port: u16) -> Arc<SandboxNetworkConfig> {
    let config: OrgSandboxConfig = toml::from_str(&format!(
        "[[network.hosts]]\nhost = \"127.0.0.1\"\nprivate = true\n{ports} = [{port}]"
    ))
    .unwrap();
    Arc::new(config.network)
}

fn listed(port: u16) -> Arc<SandboxNetworkConfig> {
    listed_for("https_ports", port)
}

/// What the guest prints doing `operations` against a server listed for
/// `ports`, and how many bytes the server got.
async fn perform(tls_server: bool, ports: &str, operations: &str, sent: usize) -> (String, usize) {
    let server = Server::start(tls_server).await;
    let port = server.port;
    let root = tempfile::tempdir().unwrap();
    let sandbox = sandbox(root.path(), include_str!("network.wat")).with_network_environment(
        NetworkEnvironment {
            resolver: None,
            root_certificates: vec![server.ca.clone()],
        },
    );
    let request =
        CodeRequest::new(format!("{port};{operations}")).with_network(listed_for(ports, port));
    let printed = printed(&sandbox, request).await;
    (printed, server.received(sent).await)
}

/// Until `run-shell` gets the network, not even a guest that calls the host
/// itself has one in a shell run.
#[tokio::test]
async fn a_shell_run_has_no_network() {
    let server = Server::start(true).await;
    let port = server.port;
    let (python, shell) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let guest = include_str!("network.wat");
    let sandbox = sandbox(python.path(), guest).with_shell_of(sandbox(shell.path(), guest));
    let mut request = CodeRequest::new(format!("{port};c")).with_network(listed(port));
    request.language = CodeLanguage::Shell;

    let printed = printed(&sandbox, request).await;

    assert_eq!(printed, "c 5\n");
}

#[tokio::test]
async fn an_https_port_takes_tls_and_nothing_before_it() {
    let (printed, received) = perform(true, "https_ports", "cuW", REQUEST).await;
    assert_eq!(printed, "c ok\nu ok\nW ok\n");
    assert_eq!(received, REQUEST);

    for (operations, expected) in [
        // Plain text is refused, and so is the upgrade that follows it.
        ("cwuw", "c ok\nw 5\nu 05\nw 5\n"),
        ("cru", "c ok\nr 5\nu 05\n"),
    ] {
        let (printed, received) = perform(false, "https_ports", operations, 0).await;
        assert_eq!(printed, expected, "{operations}");
        assert_eq!(received, 0, "{operations}");
    }
}

#[tokio::test]
async fn an_http_port_takes_no_upgrade_and_nothing_after_asking_for_one() {
    let (printed, received) = perform(false, "http_ports", "cwuwr", REQUEST).await;

    assert_eq!(printed, "c ok\nw ok\nu 05\nw 5\nr 5\n");
    assert_eq!(received, REQUEST);
}

#[tokio::test]
async fn a_handle_that_was_not_opened_is_refused() {
    let (printed, received) = perform(true, "https_ports", "nwrWRuxX", 0).await;

    assert_eq!(printed, "w 6\nr 6\nW 3\nR 3\nu 3\n");
    assert_eq!(received, 0);
}

#[tokio::test]
async fn a_handle_of_one_kind_is_refused_as_the_other() {
    // Plain text on the TLS handle, and TLS data on the TCP handle.
    let (printed, received) = perform(true, "https_ports", "cuswr", 0).await;
    assert_eq!(printed, "c ok\nu ok\nw 6\nr 6\n");
    assert_eq!(received, 0);

    let (printed, received) = perform(true, "https_ports", "ctWR", 0).await;
    assert_eq!(printed, "c ok\nW 3\nR 3\n");
    assert_eq!(received, 0);
}

/// The engine frees the connection slot when a handle is closed as the other
/// kind, and leaves the stream open.
#[tokio::test]
async fn closing_a_connection_as_the_other_kind_frees_nothing() {
    for (open, refused) in [("cusx", "c 5\n"), ("ctX", "c 5\n")] {
        let operations = format!("{}c", open.repeat(10));

        let (printed, _) = perform(true, "https_ports", &operations, 0).await;

        assert!(printed.ends_with(refused), "{open}: {printed}");
        assert_eq!(printed.matches("c ok").count(), 10, "{open}: {printed}");
    }
}

#[tokio::test]
async fn a_closed_connection_frees_its_slot() {
    for open in ["cx", "cuX"] {
        let operations = format!("{}c", open.repeat(10));

        let (printed, _) = perform(true, "https_ports", &operations, 0).await;

        assert_eq!(printed.matches("c ok").count(), 11, "{open}: {printed}");
    }
}
