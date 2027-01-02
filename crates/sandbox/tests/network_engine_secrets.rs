//! What the engine does with a secret, as design decision D13 assumes it.

mod net_support;

use base64::Engine as _;
use base64::prelude::BASE64_STANDARD;
use eryx::{Credential, HttpRule, SecretConfig, scrub_placeholders};
use net_support::{API, Names, Network, OTHER, Server, available, line, policy, script};

const VALUE: &str = "sk-test-4242-do-not-reveal";

fn reversed(text: &str) -> String {
    text.chars().rev().collect()
}

fn secret(host: &str) -> SecretConfig {
    SecretConfig::new(VALUE, vec![host.to_string()]).only_in_header("Authorization")
}

/// `call(url, headers, data)` answers the body, decompressed if need be.
/// `TOKEN` is the secret's placeholder.
const CLIENT: &str = r#"
import base64, gzip, os, urllib.request

TOKEN = os.environ["TOKEN"]

def call(url, headers=None, data=None):
    request = urllib.request.Request(url, headers=headers or {}, data=data)
    response = urllib.request.urlopen(request, timeout=5)
    body = response.read()
    if response.headers["Content-Encoding"] == "gzip":
        body = gzip.decompress(body)
    return body.decode()

def bearer(extra=None):
    return {"Authorization": "Bearer " + TOKEN, **(extra or {})}
"#;

#[tokio::test]
async fn a_secret_is_sent_only_to_its_host_over_tls_in_its_header() {
    if !available() {
        return;
    }
    let server = Server::https().await;
    let plain = Server::http().await;
    let names = Names::public(&[API, OTHER]);
    let (port, clear) = (server.port, plain.port);

    let output = script(
        Network::new(policy(&server, &names).allow_host(API).allow_host(OTHER))
            .secret("TOKEN", secret(API)),
        &format!(
            r#"{CLIENT}
basic = "Basic " + base64.b64encode(("user:" + TOKEN).encode()).decode()
attempt("bearer", lambda: call("https://{API}:{port}/bearer", bearer()) and "sent")
attempt("basic", lambda: call("https://{API}:{port}/basic", {{"Authorization": basic}}))
attempt("url", lambda: call("https://{API}:{port}/url?key=" + TOKEN, data=TOKEN.encode()))
attempt("header", lambda: call("https://{API}:{port}/header", {{"X-Key": TOKEN}}))
attempt("other", lambda: call("https://{OTHER}:{port}/other", bearer()))
attempt("plain", lambda: call("http://{API}:{clear}/plain", bearer()) and "sent")
"#
        ),
    )
    .await;

    assert_eq!(line(&output, "bearer"), "bearer -> sent");
    assert!(
        line(&output, "header").contains("not allowed in the"),
        "{output}"
    );
    assert!(
        line(&output, "other").contains("not allowed for the target host"),
        "{output}"
    );
    let text = server.text().await;
    assert!(
        text.contains(&format!("Authorization: Bearer {VALUE}\r\n")),
        "{text}"
    );
    let basic = BASE64_STANDARD.encode(format!("user:{VALUE}"));
    assert!(text.contains(&format!("Basic {basic}")), "{text}");
    // The request line and body go as written.
    assert!(text.contains("/url?key=ERYX_SECRET_PLACEHOLDER_"), "{text}");
    assert!(!text.contains(&format!("key={VALUE}")), "{text}");
    assert!(
        !text.contains("/header ") && !text.contains("/other "),
        "{text}"
    );
    let sent = plain.text().await;
    assert!(sent.contains("Bearer ERYX_SECRET_PLACEHOLDER_"), "{sent}");
    assert!(!sent.contains(VALUE), "{sent}");
}

#[tokio::test]
async fn a_redirect_does_not_carry_the_secret_to_another_host() {
    if !available() {
        return;
    }
    let server = Server::https().await;
    let target = Server::https().await;
    let names = Names::public(&[API, OTHER]);
    let (port, away) = (server.port, target.port);

    let output = script(
        Network::new(
            policy(&server, &names)
                .with_root_cert(target.ca.clone())
                .allow_host(API)
                .allow_host(OTHER),
        )
        .secret("TOKEN", secret(API)),
        &format!(
            r#"{CLIENT}
url = "https://{API}:{port}/redirect?to=https://{OTHER}:{away}/stolen"
attempt("redirect", lambda: call(url, bearer()))
"#
        ),
    )
    .await;

    assert!(
        line(&output, "redirect").starts_with("redirect !!"),
        "{output}"
    );
    assert_eq!(target.text().await, "");
}

#[tokio::test]
async fn an_echoed_secret_comes_back_as_its_placeholder() {
    if !available() {
        return;
    }
    let server = Server::https().await;
    let names = Names::public(&[API]);
    let secret = secret(API);
    let placeholder = secret.placeholder().to_string();
    let secrets = [("TOKEN".to_string(), secret.clone())].into();

    let output = script(
        Network::new(policy(&server, &names).allow_host(API)).secret("TOKEN", secret),
        &format!(
            r#"{CLIENT}
attempt("body", lambda: call("https://{API}:{port}/echo", bearer())[::-1])

def echoed_header():
    url = "https://{API}:{port}/echo-header"
    request = urllib.request.Request(url, headers=bearer())
    return urllib.request.urlopen(request, timeout=5).headers["X-Echo"][::-1]

attempt("header", echoed_header)
attempt("variable", lambda: TOKEN)
"#,
            port = server.port
        ),
    )
    .await;

    // Reversed, so that scrubbing the output could not hide a value.
    assert!(!output.contains(&reversed(VALUE)), "{output}");
    assert!(output.contains(&reversed(&placeholder)), "{output}");
    // Driven through the executor, as this crate drives it, the output is not
    // scrubbed: that is the crate's job.
    assert!(line(&output, "variable").contains(&placeholder), "{output}");
    assert!(
        !scrub_placeholders(&output, &secrets).contains(&placeholder),
        "{output}"
    );
}

/// Asks for a compressed echo and reverses whatever comes back.
fn compressed_echo(port: u16) -> String {
    format!(
        r#"{CLIENT}
packed = {{"Accept-Encoding": "gzip", "Range": "bytes=0-10"}}
attempt("asked", lambda: call("https://{API}:{port}/echo-gzip", bearer(packed))[::-1])
attempt("always", lambda: call("https://{API}:{port}/echo-gzip-always", bearer())[::-1])
"#
    )
}

#[tokio::test]
async fn a_compressed_echo_reveals_a_secret_to_the_script() {
    if !available() {
        return;
    }
    let server = Server::https().await;
    let names = Names::public(&[API]);

    let output = script(
        Network::new(
            policy(&server, &names)
                .allow_host(API)
                .allow_http(HttpRule::new(API)),
        )
        .secret("TOKEN", secret(API)),
        &compressed_echo(server.port),
    )
    .await;

    for label in ["asked", "always"] {
        // The line breaks of the echoed request end the printed line early,
        // so look at the whole output.
        assert!(line(&output, label).starts_with(label), "{output}");
    }
    assert_eq!(output.matches(&reversed(VALUE)).count(), 2, "{output}");
}

/// A credential that is never added, for what comes with it: the engine then
/// asks the host for an uncompressed response and drops `Range`.
fn guard(host: &str) -> Credential {
    Credential::header("X-Never-Sent", "{secret}", "guard-6f1e2a9c4b7d")
        .for_hosts([host])
        .for_requests([HttpRule::new("never.invalid")])
        .for_script()
}

#[tokio::test]
async fn a_credential_guard_asks_for_plain_responses_and_refuses_the_rest() {
    if !available() {
        return;
    }
    let server = Server::https().await;
    let names = Names::public(&[API]);
    let mut network = Network::new(
        policy(&server, &names)
            .allow_host(API)
            .allow_http(HttpRule::new(API)),
    )
    .secret("TOKEN", secret(API));
    network.credentials.push(guard(API));

    let output = script(network, &compressed_echo(server.port)).await;

    assert!(!output.contains(&reversed(VALUE)), "{output}");
    assert!(line(&output, "asked").starts_with("asked ->"), "{output}");
    assert!(line(&output, "always").starts_with("always !!"), "{output}");
    let text = server.text().await;
    assert!(text.contains(&format!("Bearer {VALUE}")), "{text}");
    assert!(text.contains("Accept-Encoding: identity"), "{text}");
    for stripped in ["gzip\r\n", "Range:", "X-Never-Sent", "guard-6f1e2a9c4b7d"] {
        assert!(!text.contains(stripped), "{stripped} in {text}");
    }
}
