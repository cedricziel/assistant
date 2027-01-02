//! Integration tests for `HttpRequestActionExecutor`.
//!
//! Uses `wiremock::MockServer` + an injected `reqwest::Client` to exercise
//! the action against deterministic HTTP responses.

use std::time::Duration;

use assistant_workflow::{WorkflowActionExecutor, WorkflowActionInput};
use assistant_workflow_http::{HostPolicy, HttpRequestActionExecutor};
use reqwest::Client;
use serde_json::{Value, json};
use wiremock::matchers::{body_json, method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

/// A reqwest client with the TLS crypto provider installed. Integration tests
/// do not link `assistant-core` on their own, so its test-tls hook never runs.
fn client() -> Client {
    assistant_core::tls::install_crypto_provider();
    Client::new()
}

fn make_input(config: Value, trigger_payload: Value) -> WorkflowActionInput {
    WorkflowActionInput {
        run_id: uuid::Uuid::new_v4(),
        workflow_id: uuid::Uuid::new_v4(),
        node_id: "http_action".into(),
        config,
        trigger_payload,
        step_outputs: Default::default(),
    }
}

fn is_success(result: &assistant_workflow::WorkflowActionResult) -> bool {
    result.outcome_label == "success"
}

#[tokio::test]
async fn happy_path_post_returns_success() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/hook"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({"ok": true})))
        .mount(&server)
        .await;

    let executor = HttpRequestActionExecutor::with_client(client(), Duration::from_secs(5));
    let input = make_input(
        json!({
            "url": format!("{}/hook", server.uri()),
            "method": "POST",
            "body": {"hello": "world"},
        }),
        json!({}),
    );

    let result = executor.execute(input).await.unwrap();
    assert!(is_success(&result), "expected success outcome");
    let output = result.output.expect("output should be present");
    assert_eq!(output.get("status").and_then(Value::as_u64), Some(200));
    assert_eq!(output.get("ok").and_then(Value::as_bool), Some(true));
    assert_eq!(
        output
            .get("body_json")
            .and_then(|v| v.get("ok"))
            .and_then(Value::as_bool),
        Some(true)
    );
}

#[tokio::test]
async fn non_success_status_returns_failure() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/fail"))
        .respond_with(ResponseTemplate::new(503).set_body_string("nope"))
        .mount(&server)
        .await;

    let executor = HttpRequestActionExecutor::with_client(client(), Duration::from_secs(2));
    let input = make_input(json!({"url": format!("{}/fail", server.uri())}), json!({}));

    let result = executor.execute(input).await.unwrap();
    assert!(!is_success(&result), "expected failure outcome");
    let output = result.output.expect("output should be present");
    assert_eq!(output.get("status").and_then(Value::as_u64), Some(503));
    assert_eq!(output.get("ok").and_then(Value::as_bool), Some(false));
}

#[tokio::test]
async fn body_from_trigger_uses_trigger_payload() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/echo"))
        .and(body_json(json!({"from_trigger": true})))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({})))
        .mount(&server)
        .await;

    let executor = HttpRequestActionExecutor::with_client(client(), Duration::from_secs(2));
    let input = make_input(
        json!({
            "url": format!("{}/echo", server.uri()),
            "body_from_trigger": true,
        }),
        json!({"from_trigger": true}),
    );

    let result = executor.execute(input).await.unwrap();
    assert!(is_success(&result), "should succeed");
}

/// An executor allowed to reach `allowed` but not `blocked`.
fn restricted(allowed: &[&str], blocked: &[&str]) -> HttpRequestActionExecutor {
    assistant_core::tls::install_crypto_provider();
    let hosts = |names: &[&str]| names.iter().map(|n| n.to_string()).collect::<Vec<_>>();
    HttpRequestActionExecutor::with_host_policy(
        HostPolicy::new(&hosts(allowed), &hosts(blocked)),
        Duration::from_secs(2),
    )
    .unwrap()
}

/// A server that answers `/ok` with 200 and redirects `/moved` to
/// `http://localhost`, a second name for the same address.
async fn redirecting_server() -> MockServer {
    let server = MockServer::start().await;
    Mock::given(path("/ok"))
        .respond_with(ResponseTemplate::new(200))
        .mount(&server)
        .await;
    let target = format!("http://localhost:{}/ok", server.address().port());
    Mock::given(path("/moved"))
        .respond_with(ResponseTemplate::new(307).insert_header("location", target))
        .mount(&server)
        .await;
    server
}

async fn get(
    executor: &HttpRequestActionExecutor,
    url: String,
) -> anyhow::Result<assistant_workflow::WorkflowActionResult> {
    executor
        .execute(make_input(json!({"url": url, "method": "GET"}), json!({})))
        .await
}

#[tokio::test]
async fn host_policy_limits_the_requested_host() {
    let server = redirecting_server().await;
    let url = format!("{}/ok", server.uri());

    for (allowed, blocked, denied) in [
        (&[][..], &[][..], None),
        (&["127.0.0.1"], &[], None),
        (
            &["example.com"],
            &[],
            Some("not in allowed workflow host list"),
        ),
        (&[], &["127.0.0.1"], Some("blocked by workflow policy")),
        (
            &["127.0.0.1"],
            &["127.0.0.1"],
            Some("blocked by workflow policy"),
        ),
    ] {
        let result = get(&restricted(allowed, blocked), url.clone()).await;
        match denied {
            None => assert!(is_success(&result.unwrap()), "{allowed:?} {blocked:?}"),
            Some(reason) => {
                let error = result.unwrap_err().to_string();
                assert!(error.contains(reason), "{allowed:?} {blocked:?}: {error}");
            }
        }
    }
}

#[tokio::test]
async fn host_policy_ignores_case_and_a_trailing_dot() {
    for blocked in ["Example.COM", "example.com."] {
        let error = get(&restricted(&[], &[blocked]), "http://EXAMPLE.com./".into())
            .await
            .unwrap_err();
        assert!(error.to_string().contains("blocked"), "{blocked}: {error}");
    }
}

#[tokio::test]
async fn host_policy_also_covers_redirects() {
    let server = redirecting_server().await;
    let url = format!("{}/moved", server.uri());

    for executor in [
        restricted(&["127.0.0.1"], &[]),
        restricted(&[], &["localhost"]),
    ] {
        let result = get(&executor, url.clone()).await.unwrap();
        assert!(!is_success(&result));
        let note = result.note.unwrap();
        assert!(note.contains("localhost"), "{note}");
    }
    let paths: Vec<_> = server.received_requests().await.unwrap();
    assert!(paths.iter().all(|r| r.url.path() == "/moved"), "{paths:?}");

    let both = restricted(&["127.0.0.1", "localhost"], &[]);
    assert!(is_success(&get(&both, url).await.unwrap()));
}

#[tokio::test]
async fn json_pointer_extracts_field() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/data"))
        .respond_with(
            ResponseTemplate::new(200).set_body_json(json!({"data": {"nested": "value"}})),
        )
        .mount(&server)
        .await;

    let executor = HttpRequestActionExecutor::with_client(client(), Duration::from_secs(2));
    let input = make_input(
        json!({
            "url": format!("{}/data", server.uri()),
            "response": {"json_pointer": "/data/nested"},
        }),
        json!({}),
    );

    let result = executor.execute(input).await.unwrap();
    let output = result.output.expect("output should be present");
    assert_eq!(
        output.get("mapped").and_then(Value::as_str),
        Some("value"),
        "mapped should hold the value at /data/nested"
    );
}

#[tokio::test]
async fn invalid_url_fails() {
    let executor = HttpRequestActionExecutor::with_client(client(), Duration::from_secs(2));
    let input = make_input(json!({"url": "not-a-url"}), json!({}));

    let err = executor.execute(input).await.unwrap_err();
    assert!(
        err.to_string().contains("invalid url"),
        "expected URL parse error, got: {err}"
    );
}

#[tokio::test]
async fn missing_url_fails() {
    let executor = HttpRequestActionExecutor::with_client(client(), Duration::from_secs(2));
    let input = make_input(json!({}), json!({}));

    let err = executor.execute(input).await.unwrap_err();
    assert!(
        err.to_string().contains("missing 'url'"),
        "expected missing-url error, got: {err}"
    );
}
