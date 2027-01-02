//! What the engine lets a script reach, as design decision D13 assumes it.

mod net_support;

use std::net::IpAddr;
use std::sync::Arc;

use eryx::HttpRule;
use net_support::{API, Names, Network, OTHER, Server, available, line, policy, script};

#[tokio::test]
async fn the_standard_library_clients_reach_a_listed_host_over_https() {
    if !available() {
        return;
    }
    let server = Server::https().await;
    let names = Names::public(&[API]);
    let port = server.port;

    let output = script(
        Network::new(policy(&server, &names).allow_host(API)),
        &format!(
            r#"
import asyncio, http.client, socket, ssl, urllib.request

def urllib_get():
    return urllib.request.urlopen("https://{API}:{port}/urllib", timeout=5).read()

def urllib_post():
    data = b"body-of-post"
    return urllib.request.urlopen("https://{API}:{port}/post", data=data, timeout=5).status

def http_client():
    connection = http.client.HTTPSConnection("{API}", {port}, timeout=5)
    connection.request("GET", "/http-client")
    return connection.getresponse().read()

def plain_socket():
    context = ssl.create_default_context()
    with socket.create_connection(("{API}", {port}), timeout=5) as raw:
        with context.wrap_socket(raw, server_hostname="{API}") as tls:
            tls.sendall(b"GET /socket HTTP/1.1\r\nHost: {API}\r\n\r\n")
            return tls.recv(1024).split(b"\r\n")[0]

attempt("urllib", urllib_get)
attempt("post", urllib_post)
attempt("http.client", http_client)
attempt("socket", plain_socket)

async def streams():
    reader, writer = await asyncio.open_connection("{API}", {port}, ssl=True)
    writer.write(b"GET /asyncio HTTP/1.1\r\nHost: {API}\r\n\r\n")
    await writer.drain()
    return await reader.readline()

try:
    print("asyncio ->", await streams())
except BaseException as error:
    print("asyncio !!", type(error).__name__, error)
"#
        ),
    )
    .await;

    assert_eq!(line(&output, "urllib"), "urllib -> b'ok'");
    assert_eq!(line(&output, "post"), "post -> 200");
    assert_eq!(line(&output, "http.client"), "http.client -> b'ok'");
    assert_eq!(line(&output, "socket"), "socket -> b'HTTP/1.1 200 OK'");
    assert!(
        line(&output, "asyncio").starts_with("asyncio !! NotImplementedError"),
        "{output}"
    );
    let received = server.received().await;
    assert!(
        received
            .iter()
            .all(|r| r.server_name.as_deref() == Some(API)),
        "{received:?}"
    );
    let text = server.text().await;
    for sent in [
        "GET /urllib ",
        "POST /post ",
        "body-of-post",
        "GET /http-client ",
        "GET /socket ",
    ] {
        assert!(text.contains(sent), "{sent} missing from {text}");
    }
}

#[tokio::test]
async fn an_unlisted_host_is_neither_looked_up_nor_connected_to() {
    if !available() {
        return;
    }
    let server = Server::https().await;
    let names = Names::public(&[API, OTHER]);
    let port = server.port;

    let output = script(
        Network::new(policy(&server, &names).allow_host(API)),
        &format!(
            r#"
import urllib.request

def get(host):
    return urllib.request.urlopen(f"https://{{host}}:{port}/", timeout=5).read()

attempt("other", lambda: get("{OTHER}"))
attempt("subdomain", lambda: get("secret-in-a-name.{API}"))
attempt("suffix", lambda: get("{API}.evil.test"))
attempt("loopback", lambda: get("127.0.0.1"))
attempt("decimal", lambda: get("2130706433"))
attempt("hex", lambda: get("0x7f.1"))
attempt("v6", lambda: get("[::1]"))
attempt("mapped", lambda: get("[::ffff:127.0.0.1]"))
attempt("spelled", lambda: get("{upper}."))
"#,
            upper = API.to_uppercase()
        ),
    )
    .await;

    for label in [
        "other",
        "subdomain",
        "suffix",
        "loopback",
        "decimal",
        "hex",
        "v6",
        "mapped",
    ] {
        assert!(
            line(&output, label).contains("not in allowed list"),
            "{output}"
        );
    }
    assert_eq!(line(&output, "spelled"), "spelled -> b'ok'");
    assert_eq!(server.connections().await, 1);
    assert_eq!(names.asked().len(), 1, "{:?}", names.asked());
}

#[tokio::test]
async fn a_listed_host_at_a_private_address_is_refused() {
    if !available() {
        return;
    }
    let server = Server::https().await;
    let names = Names::public(&[]);
    let private = [
        "127.0.0.2",
        "0.0.0.0",
        "10.0.0.1",
        "172.16.0.1",
        "192.168.1.1",
        "169.254.169.254",
        "100.64.0.1",
        "224.0.0.1",
        "255.255.255.255",
        "::",
        "::1",
        "fd00::1",
        "fe80::1",
        "::ffff:10.0.0.1",
        "::ffff:169.254.169.254",
        "::127.0.0.2",
        "64:ff9b::a00:1",
        "2002:a00:1::",
    ];
    let mut config = policy(&server, &names);
    let mut hosts = Vec::new();
    for (i, address) in private.iter().enumerate() {
        let host = format!("p{i}.example.test");
        names.answer(&host, &[address.parse::<IpAddr>().expect("an address")]);
        config = config.allow_host(host.clone());
        hosts.push(host);
    }
    // Numeric hosts, listed as literals.
    for literal in ["127.0.0.2", "2130706434", "0x7f.0.0.2", "[::1]"] {
        config = config.allow_host(literal);
        hosts.push(literal.to_string());
    }

    let output = script(
        Network::new(config),
        &format!(
            r#"
import urllib.request

def get(host):
    return urllib.request.urlopen(f"http://{{host}}:{port}/", timeout=5).read()

for host in {hosts:?}:
    attempt(host, lambda: get(host))
"#,
            port = server.port
        ),
    )
    .await;

    for host in &hosts {
        assert!(
            line(&output, host).contains("resolves to a blocked network"),
            "{host}: {output}"
        );
    }
}

#[tokio::test]
async fn an_internal_host_reaches_its_private_address() {
    if !available() {
        return;
    }
    let server = Server::https().await;
    let names = Names::public(&[API, OTHER]);
    let port = server.port;
    // The server's address is private here: nothing allows it by network.
    let config = eryx::NetConfig::default()
        .with_root_cert(server.ca.clone())
        .with_resolver(names.clone())
        .allow_host(API)
        .allow_host(OTHER)
        .allow_host("127.0.0.1")
        .allow_internal_host(API)
        .allow_internal_host("127.0.0.1");
    let code = format!(
        r#"
import urllib.request

def get(host):
    return urllib.request.urlopen(f"https://{{host}}:{port}/", timeout=5).read()

for host in ["{API}", "{OTHER}", "127.0.0.1"]:
    attempt(host, lambda: get(host))
"#
    );

    let by_default = script(Network::new(config.clone()), &code).await;
    let unblocked = script(
        Network::new(config.with_blocked_hosts(Vec::<String>::new())),
        &code,
    )
    .await;

    // The default patterns refuse a listed literal whatever else allows it.
    assert!(
        line(&by_default, "127.0.0.1").contains("is blocked"),
        "{by_default}"
    );
    assert_eq!(line(&unblocked, API), format!("{API} -> b'ok'"));
    assert_eq!(line(&unblocked, "127.0.0.1"), "127.0.0.1 -> b'ok'");
    assert!(
        line(&unblocked, OTHER).contains("resolves to a blocked network"),
        "{unblocked}"
    );
}

#[tokio::test]
async fn the_address_that_was_checked_is_the_one_connected_to() {
    if !available() {
        return;
    }
    let server = Server::https().await;
    let names = Arc::new(Names::default());
    names.answer(API, &[net_support::PUBLIC]);
    names.answer(API, &["127.0.0.2".parse().expect("an address")]);
    // Of a mixed answer only the allowed address is used.
    names.answer(
        OTHER,
        &["10.0.0.1".parse().expect("an address"), net_support::PUBLIC],
    );

    let output = script(
        Network::new(policy(&server, &names).allow_host(API).allow_host(OTHER)),
        &format!(
            r#"
import urllib.request

def get(host):
    return urllib.request.urlopen(f"https://{{host}}:{port}/", timeout=5).read()

attempt("first", lambda: get("{API}"))
attempt("rebound", lambda: get("{API}"))
attempt("mixed", lambda: get("{OTHER}"))
"#,
            port = server.port
        ),
    )
    .await;

    assert_eq!(line(&output, "first"), "first -> b'ok'");
    assert!(
        line(&output, "rebound").contains("resolves to a blocked network"),
        "{output}"
    );
    assert_eq!(line(&output, "mixed"), "mixed -> b'ok'");
    // One lookup for each connection, so no second answer to connect to.
    assert_eq!(names.asked(), [API, API, OTHER]);
}

#[tokio::test]
async fn a_redirect_is_checked_like_any_request() {
    if !available() {
        return;
    }
    let server = Server::https().await;
    let target = Server::https().await;
    let names = Names::public(&[API, OTHER]);
    names.answer("inside.example.test", &["10.0.0.1".parse().expect("one")]);
    let (port, away) = (server.port, target.port);

    let output = script(
        Network::new(
            policy(&server, &names)
                .allow_host(API)
                .allow_host("inside.example.test"),
        ),
        &format!(
            r#"
import urllib.request

def follow(to):
    return urllib.request.urlopen(f"https://{API}:{port}/redirect?to={{to}}", timeout=5).read()

attempt("unlisted", lambda: follow("https://{OTHER}:{away}/"))
attempt("private", lambda: follow("https://inside.example.test:{away}/"))
attempt("literal", lambda: follow("https://127.0.0.1:{away}/"))
"#
        ),
    )
    .await;

    assert!(
        line(&output, "unlisted").contains("not in allowed list"),
        "{output}"
    );
    assert!(
        line(&output, "private").contains("resolves to a blocked network"),
        "{output}"
    );
    assert!(
        line(&output, "literal").contains("not in allowed list"),
        "{output}"
    );
    assert_eq!(target.connections().await, 0);
}

#[tokio::test]
async fn tls_is_bound_to_the_connected_host_and_always_verified() {
    if !available() {
        return;
    }
    let server = Server::https().await;
    let untrusted = Server::https().await;
    let names = Names::public(&[API, OTHER]);
    let (port, bad) = (server.port, untrusted.port);

    let output = script(
        // `OTHER` is listed too, so only the binding refuses it.
        Network::new(policy(&server, &names).allow_host(API).allow_host(OTHER)),
        &format!(
            r#"
import socket, ssl, urllib.request

def asked_for(name):
    context = ssl.create_default_context()
    with socket.create_connection(("{API}", {port}), timeout=5) as raw:
        context.wrap_socket(raw, server_hostname=name)

def unverified():
    context = ssl.create_default_context()
    context.check_hostname = False
    context.verify_mode = ssl.CERT_NONE
    url = "https://{API}:{bad}/"
    return urllib.request.urlopen(url, context=context, timeout=5).read()

attempt("sni", lambda: asked_for("{OTHER}"))
attempt("unverified", unverified)
"#
        ),
    )
    .await;

    assert!(
        line(&output, "sni").contains("does not match the connected host"),
        "{output}"
    );
    assert!(
        line(&output, "unverified").starts_with("unverified !!"),
        "{output}"
    );
    assert_eq!(untrusted.text().await, "");
    assert_eq!(server.text().await, "");
}

/// The requests a script makes to get one host's connection to carry
/// something else.
fn disguised(port: u16) -> String {
    format!(
        r#"
import socket, ssl, urllib.request

def send(data, tls=True):
    with socket.create_connection(("{API}", {port}), timeout=5) as raw:
        if tls:
            context = ssl.create_default_context()
            raw = context.wrap_socket(raw, server_hostname="{API}")
        raw.sendall(data)
        return raw.recv(1024).split(b"\r\n")[0]

def request(target="/", method="GET", host="{API}", extra=""):
    head = f"{{method}} {{target}} HTTP/1.1\r\nHost: {{host}}\r\n{{extra}}\r\n"
    return send(head.encode())

attempt("host", lambda: request(host="{OTHER}", target="/host"))
attempt("absolute", lambda: request(target="http://{OTHER}/absolute"))
attempt("connect", lambda: request(method="CONNECT", target="{OTHER}:443"))
attempt("two-lengths", lambda: request(extra="Content-Length: 0\r\nTransfer-Encoding: chunked\r\n"))
attempt("h2", lambda: send(b"PRI * HTTP/2.0\r\n\r\nSM\r\n\r\n"))
attempt("no-host", lambda: send(b"GET /no-host HTTP/1.1\r\n\r\n"))
"#
    )
}

/// Bytes that are no protocol at all, sent as they are.
fn binary(port: u16) -> String {
    format!(
        r#"
import socket

def send():
    with socket.create_connection(("{API}", {port}), timeout=5) as raw:
        raw.sendall(b"\x00\x01binary\r\n\r\n")

attempt("binary", send)
"#
    )
}

#[tokio::test]
async fn a_listed_host_without_a_rule_takes_any_bytes() {
    if !available() {
        return;
    }
    let server = Server::https().await;
    let plain = Server::http().await;
    let names = Names::public(&[API]);
    let config = policy(&server, &names).allow_host(API);

    let output = script(Network::new(config.clone()), &disguised(server.port)).await;
    let sent = script(Network::new(config), &binary(plain.port)).await;

    // The server would route by `Host`, which may name an unlisted site.
    assert_eq!(line(&output, "host"), "host -> b'HTTP/1.1 200 OK'");
    assert!(server.text().await.contains(&format!("Host: {OTHER}")));
    assert!(plain.text().await.contains("binary"), "{sent}");
}

#[tokio::test]
async fn a_rule_without_limits_leaves_only_http_that_names_the_host() {
    if !available() {
        return;
    }
    let server = Server::https().await;
    let plain = Server::http().await;
    let names = Names::public(&[API]);
    let config = policy(&server, &names)
        .allow_host(API)
        .allow_http(HttpRule::new(API));

    let output = script(Network::new(config.clone()), &disguised(server.port)).await;
    let sent = script(Network::new(config), &binary(plain.port)).await;

    for label in ["host", "absolute", "connect", "two-lengths", "h2"] {
        assert!(line(&output, label).contains("!!"), "{label}: {output}");
    }
    assert!(line(&sent, "binary").contains("!!"), "{sent}");
    assert_eq!(plain.text().await, "");
    // A request that names no host at all is not a disagreement to the engine.
    assert_eq!(line(&output, "no-host"), "no-host -> b'HTTP/1.1 200 OK'");
    let received = server.received().await;
    assert_eq!(received.len(), 1, "{received:?}");
    assert!(received[0].bytes.starts_with("GET /no-host "));
}

#[tokio::test]
async fn every_request_on_an_open_connection_is_checked() {
    if !available() {
        return;
    }
    let server = Server::https().await;
    let names = Names::public(&[API]);

    let output = script(
        Network::new(
            policy(&server, &names)
                .allow_host(API)
                .allow_http(HttpRule::new(API).with_methods(["GET"])),
        ),
        &format!(
            r#"
import socket, ssl

def head(target, method="GET", host="{API}"):
    return f"{{method}} {{target}} HTTP/1.1\r\nHost: {{host}}\r\n\r\n".encode()

def connect():
    raw = socket.create_connection(("{API}", {port}), timeout=5)
    return ssl.create_default_context().wrap_socket(raw, server_hostname="{API}")

def send(tls, data):
    tls.sendall(data)
    return tls.recv(1024).split(b"\r\n")[0]

first, second, third = connect(), connect(), connect()
attempt("allowed", lambda: send(first, head("/one")))
attempt("other-host", lambda: send(first, head("/two", host="{OTHER}")))
attempt("after", lambda: send(first, head("/three")))
attempt("allowed-again", lambda: send(second, head("/four")))
attempt("method", lambda: send(second, head("/five", "POST")))
attempt("pipelined", lambda: send(third, head("/six") + head("/seven", "POST")))
"#,
            port = server.port
        ),
    )
    .await;

    assert_eq!(line(&output, "allowed"), "allowed -> b'HTTP/1.1 200 OK'");
    for label in ["other-host", "after", "method", "pipelined"] {
        assert!(line(&output, label).contains("!!"), "{label}: {output}");
    }
    let targets: Vec<_> = server
        .received()
        .await
        .iter()
        .map(|r| r.bytes.split(' ').nth(1).unwrap_or_default().to_string())
        .collect();
    // Nothing of a refused write goes out, the allowed part of it included.
    assert_eq!(targets, ["/one", "/four"]);
}

#[tokio::test]
async fn a_port_pattern_and_a_rule_do_not_require_tls() {
    if !available() {
        return;
    }
    let plain = Server::http().await;
    let names = Names::public(&[API]);
    let endpoint = format!("{API}:{}", plain.port);

    let output = script(
        Network::new(
            policy(&plain, &names)
                .allow_host(endpoint.clone())
                .allow_http(HttpRule::new(endpoint)),
        ),
        &format!(
            r#"
import urllib.request
attempt("plain", lambda: urllib.request.urlopen("http://{API}:{port}/", timeout=5).read())
"#,
            port = plain.port
        ),
    )
    .await;

    assert_eq!(line(&output, "plain"), "plain -> b'ok'");
}

#[tokio::test]
async fn an_internal_host_skips_the_address_check_for_link_local_too() {
    if !available() {
        return;
    }
    let server = Server::https().await;
    let names = Names::public(&[]);
    // No scope, so the connection fails at once and no packet is sent.
    names.answer(API, &["fe80::1".parse().expect("an address")]);
    let code = format!(
        r#"
import urllib.request
attempt("link-local", lambda: urllib.request.urlopen("http://{API}/", timeout=5).read())
"#
    );
    let config = policy(&server, &names).allow_host(API);

    let refused = script(Network::new(config.clone()), &code).await;
    let internal = script(Network::new(config.allow_internal_host(API)), &code).await;

    assert!(
        line(&refused, "link-local").contains("resolves to a blocked network"),
        "{refused}"
    );
    assert!(
        !line(&internal, "link-local").contains("blocked network"),
        "{internal}"
    );
}

#[tokio::test]
async fn methods_and_paths_refuse_a_request_before_it_is_sent() {
    if !available() {
        return;
    }
    let server = Server::https().await;
    let names = Names::public(&[API]);
    let rule = HttpRule::new(API)
        .with_methods(["GET"])
        .with_paths(["/api/states"]);

    let output = script(
        Network::new(policy(&server, &names).allow_host(API).allow_http(rule)),
        &format!(
            r#"
import urllib.request

def call(path, method="GET", data=None):
    url = "https://{API}:{port}" + path
    request = urllib.request.Request(url, data=data, method=method)
    return urllib.request.urlopen(request, timeout=5).status

attempt("under", lambda: call("/api/states/light?x=1"))
attempt("post", lambda: call("/api/states", "POST", b"refused-body"))
attempt("delete", lambda: call("/api/states", "DELETE"))
attempt("sibling", lambda: call("/api/states-evil"))
attempt("above", lambda: call("/api"))
attempt("dots", lambda: call("/api/states/../services"))
attempt("escaped-dots", lambda: call("/api/states/%2e%2e/services"))
attempt("escaped-slash", lambda: call("/api/states/..%2fservices"))
attempt("double", lambda: call("//api/states"))
"#,
            port = server.port
        ),
    )
    .await;

    assert_eq!(line(&output, "under"), "under -> 200");
    for label in [
        "post",
        "delete",
        "sibling",
        "above",
        "dots",
        "escaped-dots",
        "escaped-slash",
        "double",
    ] {
        assert!(
            line(&output, label).contains("not allowed by HTTP rules"),
            "{label}: {output}"
        );
    }
    let received = server.received().await;
    assert_eq!(received.len(), 1, "{received:?}");
    assert!(received[0].bytes.starts_with("GET /api/states/light?x=1 "));
}

#[tokio::test]
async fn a_listed_host_is_reachable_on_every_port_unless_the_pattern_names_one() {
    if !available() {
        return;
    }
    let first = Server::https().await;
    let second = Server::https().await;
    let names = Names::public(&[API]);
    let code = format!(
        r#"
import urllib.request

def get(port):
    return urllib.request.urlopen(f"https://{API}:{{port}}/", timeout=5).read()

attempt("first", lambda: get({}))
attempt("second", lambda: get({}))
"#,
        first.port, second.port
    );
    let both = |server: &Server| policy(server, &names).with_root_cert(second.ca.clone());

    let any = script(Network::new(both(&first).allow_host(API)), &code).await;
    let one = script(
        Network::new(both(&first).allow_host(format!("{API}:{}", first.port))),
        &code,
    )
    .await;

    assert_eq!(line(&any, "second"), "second -> b'ok'");
    assert_eq!(line(&one, "first"), "first -> b'ok'");
    assert!(
        line(&one, "second").contains("not in allowed list"),
        "{one}"
    );
}

#[tokio::test]
async fn only_outgoing_tcp_leaves_the_sandbox() {
    if !available() {
        return;
    }
    let server = Server::https().await;
    let names = Names::public(&[API]);

    let output = script(
        Network::new(policy(&server, &names).allow_host(API)),
        r#"
import socket

def datagram():
    with socket.socket(socket.AF_INET, socket.SOCK_DGRAM) as s:
        return s.sendto(b"x", ("127.0.0.1", 53))

def raw():
    with socket.socket(socket.AF_INET, socket.SOCK_RAW, socket.IPPROTO_ICMP) as s:
        return s.sendto(b"x", ("127.0.0.1", 0))

def listen():
    with socket.socket() as s:
        s.bind(("0.0.0.0", 0))
        s.listen()
        return s.getsockname()

attempt("datagram", datagram)
attempt("raw", raw)
attempt("listen", listen)
attempt("lookup", lambda: socket.getaddrinfo("unlisted.example.test", 80)[0][4])
attempt("by-name", lambda: socket.gethostbyname("unlisted.example.test"))
"#,
    )
    .await;

    for label in ["datagram", "raw", "listen"] {
        assert!(line(&output, label).contains("!!"), "{label}: {output}");
    }
    assert!(
        !names.asked().iter().any(|n| n.starts_with("unlisted")),
        "{output}"
    );
}
