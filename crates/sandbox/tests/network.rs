//! What a script reaches through the sandbox, given an organization's
//! `[sandbox.network]`.

mod common;
mod net_support;

use std::net::IpAddr;
use std::sync::Arc;

use assistant_core::types::sandbox::SandboxConfig;
use assistant_core::types::sandbox_network::{OrgSandboxConfig, SandboxNetworkConfig};
use assistant_core::{CodeOutcome, CodeRequest, CodeSandbox, CodeStatus};
use assistant_sandbox::{EryxSandbox, NetworkEnvironment};
use net_support::{API, Names, OTHER, Server, line};

/// The sandbox, with `names` as its resolver and the server's authority.
fn sandbox(server: &Server, names: &Arc<Names>) -> Option<EryxSandbox> {
    let sandbox = common::load(&SandboxConfig::default())?;
    Some(sandbox.with_network_environment(NetworkEnvironment {
        resolver: Some(names.clone()),
        root_certificates: vec![server.ca.clone()],
    }))
}

/// The hosts of `toml`, a list of `[[network.hosts]]` entries.
fn listed(toml: &str) -> Arc<SandboxNetworkConfig> {
    let config: OrgSandboxConfig = toml::from_str(toml).expect("a valid configuration");
    Arc::new(config.network)
}

/// One private entry for `host`, which the local servers need.
fn entry(host: &str, more: &str) -> String {
    format!("[[network.hosts]]\nhost = \"{host}\"\nprivate = true\n{more}\n")
}

/// `attempt(label, call)` prints what `call` returns, or what it raises.
/// `send(port, request, tls)` writes raw bytes to a connection.
const HELPERS: &str = r#"
import socket, ssl, urllib.request

def attempt(label, call):
    try:
        print(label, "->", call())
    except BaseException as error:
        print(label, "!!", type(error).__name__, error)

def get(url):
    return urllib.request.urlopen(url, timeout=5).read()

def send(host, port, request, tls=True):
    with socket.create_connection((host, port), timeout=5) as connection:
        if tls:
            context = ssl.create_default_context()
            connection = context.wrap_socket(connection, server_hostname=host)
        connection.sendall(request.replace("\n", "\r\n").encode())
        return connection.recv(1024).split(b"\r\n")[0]
"#;

async fn run(sandbox: &EryxSandbox, network: Arc<SandboxNetworkConfig>, code: &str) -> CodeOutcome {
    let request = CodeRequest::new(format!("{HELPERS}\n{code}")).with_network(network);
    let outcome = sandbox.run(request, None).await.expect("the sandbox works");
    assert_eq!(outcome.status, CodeStatus::Completed, "{outcome:?}");
    outcome
}

#[tokio::test]
async fn the_standard_library_reaches_a_listed_host() {
    let server = Server::https().await;
    let names = Names::public(&[API]);
    let Some(sandbox) = sandbox(&server, &names) else {
        return;
    };
    let port = server.port;

    let outcome = run(
        &sandbox,
        listed(&entry(API, &format!("https_ports = [{port}]"))),
        &format!(
            r#"
import http.client

def http_client():
    connection = http.client.HTTPSConnection("{API}", {port}, timeout=5)
    connection.request("POST", "/http-client", body=b"sent-body")
    return connection.getresponse().read()

attempt("urllib", lambda: get("https://{API}:{port}/urllib"))
attempt("http.client", http_client)
attempt("socket", lambda: send("{API}", {port}, "GET /socket HTTP/1.1\nHost: {API}\n\n"))
"#
        ),
    )
    .await;

    let output = outcome.stdout;
    assert_eq!(line(&output, "urllib"), "urllib -> b'ok'");
    assert_eq!(line(&output, "http.client"), "http.client -> b'ok'");
    assert_eq!(line(&output, "socket"), "socket -> b'HTTP/1.1 200 OK'");
    let text = server.text().await;
    for sent in [
        "GET /urllib",
        "POST /http-client",
        "sent-body",
        "GET /socket",
    ] {
        assert!(text.contains(sent), "{sent}: {text}");
    }
}

#[tokio::test]
async fn nothing_but_the_listed_ports_of_the_listed_hosts_is_reached() {
    let server = Server::https().await;
    let names = Names::public(&[API, OTHER]);
    let Some(sandbox) = sandbox(&server, &names) else {
        return;
    };
    let port = server.port;

    // Listed without ports: 443 only.
    let output = run(
        &sandbox,
        listed(&entry(API, "")),
        &format!(
            r#"
attempt("port", lambda: get("https://{API}:{port}/"))
attempt("host", lambda: get("https://{OTHER}/"))
attempt("literal", lambda: get("https://127.0.0.1:{port}/"))
"#
        ),
    )
    .await
    .stdout;

    for label in ["port", "host", "literal"] {
        assert!(line(&output, label).contains("not listed"), "{output}");
    }
    assert_eq!(names.asked(), Vec::<String>::new());
    assert_eq!(server.connections().await, 0);
}

#[tokio::test]
async fn without_a_listed_host_there_is_no_network() {
    let server = Server::https().await;
    let names = Names::public(&[API]);
    let Some(sandbox) = sandbox(&server, &names) else {
        return;
    };
    let code = format!(
        r#"attempt("get", lambda: get("https://{API}:{}/"))"#,
        server.port
    );

    let output = run(&sandbox, Arc::default(), &code).await.stdout;

    assert!(line(&output, "get").contains("!!"), "{output}");
    assert_eq!(names.asked(), Vec::<String>::new());
    assert_eq!(server.connections().await, 0);
}

#[tokio::test]
async fn one_organizations_hosts_are_closed_to_another() {
    let server = Server::https().await;
    let names = Names::public(&[API, OTHER]);
    let Some(sandbox) = sandbox(&server, &names) else {
        return;
    };
    let port = server.port;
    let ports = format!("https_ports = [{port}]");
    let code = format!(
        r#"
attempt("api", lambda: get("https://{API}:{port}/"))
attempt("other", lambda: get("https://{OTHER}:{port}/"))
"#
    );

    // The same sandbox, one run after the other.
    let first = run(&sandbox, listed(&entry(API, &ports)), &code)
        .await
        .stdout;
    let second = run(&sandbox, listed(&entry(OTHER, &ports)), &code)
        .await
        .stdout;

    assert_eq!(line(&first, "api"), "api -> b'ok'");
    assert!(line(&first, "other").contains("!!"), "{first}");
    assert_eq!(line(&second, "other"), "other -> b'ok'");
    assert!(line(&second, "api").contains("!!"), "{second}");
}

#[tokio::test]
async fn an_https_port_takes_no_plain_text() {
    let server = Server::https().await;
    let names = Names::public(&[API]);
    let Some(sandbox) = sandbox(&server, &names) else {
        return;
    };
    let port = server.port;

    let output = run(
        &sandbox,
        listed(&entry(API, &format!("https_ports = [{port}]"))),
        &format!(
            r#"
attempt("urllib", lambda: get("http://{API}:{port}/plain-urllib"))
attempt("socket", lambda: send("{API}", {port}, "GET /plain-socket HTTP/1.1\nHost: {API}\n\n", tls=False))

def read_first():
    with socket.create_connection(("{API}", {port}), timeout=5) as connection:
        return connection.recv(1024)

attempt("read", read_first)
"#
        ),
    )
    .await
    .stdout;

    for label in ["urllib", "socket", "read"] {
        assert!(line(&output, label).contains("plain text"), "{output}");
    }
    assert_eq!(server.text().await, "");
}

#[tokio::test]
async fn an_http_port_takes_plain_text_and_no_tls() {
    let server = Server::http().await;
    let names = Names::public(&[API]);
    let Some(sandbox) = sandbox(&server, &names) else {
        return;
    };
    let port = server.port;

    let output = run(
        &sandbox,
        listed(&entry(API, &format!("http_ports = [{port}]"))),
        &format!(
            r#"
attempt("plain", lambda: get("http://{API}:{port}/plain"))
attempt("tls", lambda: get("https://{API}:{port}/tls"))
"#
        ),
    )
    .await
    .stdout;

    assert_eq!(line(&output, "plain"), "plain -> b'ok'");
    assert!(line(&output, "tls").contains("HTTP port"), "{output}");
    let text = server.text().await;
    assert!(text.starts_with("GET /plain "), "{text}");
    assert_eq!(text.matches("HTTP/1.1\r\n").count(), 1, "{text}");
}

#[tokio::test]
async fn a_request_that_breaks_the_entry_never_reaches_the_server() {
    let server = Server::https().await;
    let names = Names::public(&[API]);
    let Some(sandbox) = sandbox(&server, &names) else {
        return;
    };
    let port = server.port;
    let more = format!("https_ports = [{port}]\nmethods = [\"GET\"]\npaths = [\"/api/states\"]");

    let output = run(
        &sandbox,
        listed(&entry(API, &more)),
        &format!(
            r#"
def twice():
    context = ssl.create_default_context()
    with socket.create_connection(("{API}", {port}), timeout=5) as raw:
        with context.wrap_socket(raw, server_hostname="{API}") as connection:
            connection.sendall(b"GET /api/states/first HTTP/1.1\r\nHost: {API}\r\n\r\n")
            first = connection.recv(1024).split(b"\r\n")[0]
            connection.sendall(b"DELETE /api/states HTTP/1.1\r\nHost: {API}\r\n\r\n")
            return first

attempt("allowed", lambda: get("https://{API}:{port}/api/states"))
attempt("method", lambda: get(urllib.request.Request("https://{API}:{port}/api/states", data=b"x")))
attempt("path", lambda: get("https://{API}:{port}/api/services"))
attempt("host", lambda: send("{API}", {port}, "GET /api/states HTTP/1.1\nHost: {OTHER}\n\n"))
attempt("second", twice)
"#
        ),
    )
    .await
    .stdout;

    assert_eq!(line(&output, "allowed"), "allowed -> b'ok'");
    for label in ["method", "path", "host", "second"] {
        assert!(line(&output, label).contains("!!"), "{output}");
    }
    let text = server.text().await;
    assert!(text.contains("GET /api/states/first "), "{text}");
    for refused in ["POST", "DELETE", "/api/services", OTHER] {
        assert!(!text.contains(refused), "{refused}: {text}");
    }
}

/// Until secrets are substituted, the request must not leave without one.
#[tokio::test]
async fn a_host_with_a_secret_is_refused() {
    let server = Server::https().await;
    let names = Names::public(&[API, OTHER]);
    let Some(sandbox) = sandbox(&server, &names) else {
        return;
    };
    let port = server.port;
    let ports = format!("https_ports = [{port}]");
    let secret = "[[network.hosts.secrets]]\nname = \"T\"\nheader = \"Authorization\"\n\
                  value = \"value-of-the-secret\"";
    // A second entry for the same host does not open it.
    let network = [
        entry(API, &format!("{ports}\n{secret}")),
        entry(API, &ports),
        entry(OTHER, &ports),
    ]
    .concat();

    let output = run(
        &sandbox,
        listed(&network),
        &format!(
            r#"
attempt("with", lambda: get("https://{API}:{port}/with-secret"))
attempt("without", lambda: get("https://{OTHER}:{port}/without"))
"#
        ),
    )
    .await
    .stdout;

    assert!(
        line(&output, "with").contains("secrets are not sent yet"),
        "{output}"
    );
    assert_eq!(line(&output, "without"), "without -> b'ok'");
    assert!(!server.text().await.contains("/with-secret"));
}

#[tokio::test]
async fn a_private_address_needs_the_opt_in() {
    let server = Server::https().await;
    let names = Names::public(&[API]);
    let Some(sandbox) = sandbox(&server, &names) else {
        return;
    };
    let port = server.port;
    let open = format!(
        "[[network.hosts]]\nhost = \"{API}\"\nhttps_ports = [{port}]\n\
         [[network.hosts]]\nhost = \"127.0.0.1\"\nhttps_ports = [{port}]\n"
    );

    let output = run(
        &sandbox,
        listed(&open),
        &format!(
            r#"
attempt("name", lambda: get("https://{API}:{port}/"))
attempt("literal", lambda: get("https://127.0.0.1:{port}/"))
"#
        ),
    )
    .await
    .stdout;

    for label in ["name", "literal"] {
        assert!(
            line(&output, label).contains("no address it may have"),
            "{output}"
        );
    }
    // The literal went through the sandbox's resolver like the name.
    assert_eq!(names.asked(), [API, "127.0.0.1"]);
    assert_eq!(server.connections().await, 0);
}

#[tokio::test]
async fn the_opt_in_opens_no_metadata_or_link_local_address() {
    let server = Server::https().await;
    let names = Names::public(&[]);
    names.answer(
        API,
        &["169.254.169.254".parse::<IpAddr>().expect("an address")],
    );
    let Some(sandbox) = sandbox(&server, &names) else {
        return;
    };
    let network = [
        entry(API, ""),
        entry("169.254.169.254", ""),
        entry("fe80::1", ""),
    ]
    .concat();

    let output = run(
        &sandbox,
        listed(&network),
        &format!(
            r#"
attempt("name", lambda: get("https://{API}/"))
attempt("literal", lambda: get("https://169.254.169.254/"))
attempt("link-local", lambda: get("https://[fe80::1]/"))
"#
        ),
    )
    .await
    .stdout;

    for label in ["name", "literal", "link-local"] {
        assert!(
            line(&output, label).contains("no address it may have"),
            "{output}"
        );
    }
}
