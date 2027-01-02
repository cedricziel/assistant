//! Coverage for the A2A HTTP handlers using direct `oneshot` calls
//! against the built router.

#![cfg(test)]

use axum::Router;
use axum::body::Body;
use axum::http::{Method, Request, StatusCode};
use axum::routing::{delete, get, post};
use http_body_util::BodyExt;
use tower::ServiceExt;

use axum::Extension;

use assistant_core::auth::AuthContext;

use super::handlers::test_support::{test_state, test_state_and_store};
use super::handlers::{
    A2AState, build_default_agent_card, cancel_task, create_push_notification_config,
    delete_push_notification_config, get_agent_card_well_known, get_extended_agent_card,
    get_push_notification_config, get_task, list_push_notification_configs, list_tasks,
    send_message, send_message_streaming,
};
use crate::api::test_helpers::assert_statuses;

async fn make_state(base_url: &str) -> A2AState {
    test_state(base_url).await
}

/// Build a minimal Router exposing every A2A handler under test paths. A system
/// `AuthContext` extension is injected so the auth-gated handlers resolve it
/// (mirrors the `require_auth` layer in production).
fn make_app(state: A2AState) -> Router {
    Router::new()
        .route("/.well-known/agent.json", get(get_agent_card_well_known))
        .route(
            "/agent/authenticatedExtendedCard",
            get(get_extended_agent_card),
        )
        .route("/message/send", post(send_message))
        .route("/message/stream", post(send_message_streaming))
        .route("/tasks/{id}", get(get_task))
        .route("/tasks", get(list_tasks))
        .route("/tasks/{id}/cancel", post(cancel_task))
        .route("/tasks/{id}/push", post(create_push_notification_config))
        .route(
            "/tasks/{id}/push/{config_id}",
            get(get_push_notification_config),
        )
        .route("/tasks/{id}/push-list", get(list_push_notification_configs))
        .route(
            "/tasks/{id}/push/{config_id}/delete",
            delete(delete_push_notification_config),
        )
        .layer(Extension(AuthContext::system()))
        .with_state(state)
}

async fn body_json(body: Body) -> serde_json::Value {
    let b = body.collect().await.unwrap().to_bytes();
    serde_json::from_slice(&b).unwrap()
}

// ── build_default_agent_card ────────────────────────────────────────────

#[test]
fn build_default_agent_card_includes_base_url_in_supported_interface() {
    let card = build_default_agent_card("https://example.com");
    assert_eq!(card.name, "Assistant");
    assert!(!card.supported_interfaces.is_empty());
    assert_eq!(card.supported_interfaces[0].url, "https://example.com");
    assert!(!card.skills.is_empty());
    assert_eq!(card.default_input_modes, vec!["text/plain"]);
}

#[test]
fn build_default_agent_card_streaming_capability_is_true() {
    let card = build_default_agent_card("https://x.test");
    assert_eq!(card.capabilities.streaming, Some(true));
    assert_eq!(card.capabilities.push_notifications, Some(false));
}

// ── GET /.well-known/agent.json ─────────────────────────────────────────

#[tokio::test]
async fn well_known_agent_card_returns_200_with_card() {
    let app = make_app(make_state("https://example.com").await);
    let resp = app
        .oneshot(
            Request::builder()
                .uri("/.well-known/agent.json")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let json = body_json(resp.into_body()).await;
    assert_eq!(json["name"], "Assistant");
}

#[tokio::test]
async fn extended_agent_card_returns_200() {
    let app = make_app(make_state("https://example.com").await);
    let resp = app
        .oneshot(
            Request::builder()
                .uri("/agent/authenticatedExtendedCard")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let json = body_json(resp.into_body()).await;
    assert!(json["name"].is_string());
}

// ── Tasks ───────────────────────────────────────────────────────────────

#[tokio::test]
async fn unknown_tasks_and_push_configs_are_404() {
    let app = make_app(make_state("https://example.com").await);
    assert_statuses(
        app,
        &[
            ("GET", "/tasks/no-such-task", StatusCode::NOT_FOUND),
            ("POST", "/tasks/no-such-task/cancel", StatusCode::NOT_FOUND),
            (
                "GET",
                "/tasks/no-such-task/push/cfg-1",
                StatusCode::NOT_FOUND,
            ),
            (
                "DELETE",
                "/tasks/no-such-task/push/cfg-1/delete",
                StatusCode::NOT_FOUND,
            ),
        ],
    )
    .await;
}

#[tokio::test]
async fn errors_use_the_api_error_envelope() {
    let app = make_app(make_state("https://example.com").await);
    let resp = app
        .oneshot(
            Request::builder()
                .uri("/tasks/no-such-task")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::NOT_FOUND);
    assert_eq!(
        body_json(resp.into_body()).await,
        serde_json::json!({ "error": "Task 'no-such-task' not found" })
    );
}

#[tokio::test]
async fn list_tasks_with_no_tasks_returns_200_and_empty_list() {
    let app = make_app(make_state("https://example.com").await);
    let resp = app
        .oneshot(
            Request::builder()
                .uri("/tasks")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let json = body_json(resp.into_body()).await;
    assert_eq!(
        json,
        serde_json::json!({
            "tasks": [],
            "nextPageToken": "",
            "pageSize": 50,
            "totalSize": 0
        })
    );
}

#[tokio::test]
async fn get_task_returns_created_task_when_present() {
    let (state, store) = test_state_and_store("https://example.com").await;
    let task = store.create_task(None).await.unwrap();
    let id = task.id.clone();
    let app = make_app(state);
    let resp = app
        .oneshot(
            Request::builder()
                .uri(format!("/tasks/{id}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let json = body_json(resp.into_body()).await;
    assert_eq!(json["id"], id);
}

#[tokio::test]
async fn cancel_task_existing_returns_200() {
    let (state, store) = test_state_and_store("https://example.com").await;
    let task = store.create_task(None).await.unwrap();
    let id = task.id.clone();
    let app = make_app(state);
    let resp = app
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri(format!("/tasks/{id}/cancel"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
}

// ── Push notification configs ───────────────────────────────────────────

fn push_config_request_body(task_id: &str, config_id: &str) -> serde_json::Value {
    serde_json::json!({
        "taskId": task_id,
        "config": {
            "id": config_id,
            "url": "https://hook.example.com/notify",
        }
    })
}

#[tokio::test]
async fn create_push_config_for_unknown_task_returns_404() {
    let app = make_app(make_state("https://example.com").await);
    let body = push_config_request_body("no-such-task", "cfg-1");
    let resp = app
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/tasks/no-such-task/push")
                .header("Content-Type", "application/json")
                .body(Body::from(body.to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn list_push_configs_unknown_task_returns_empty_array() {
    let app = make_app(make_state("https://example.com").await);
    let resp = app
        .oneshot(
            Request::builder()
                .uri("/tasks/no-such-task/push-list")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    // The handler returns 200 with an empty configs array for unknown task.
    assert_eq!(resp.status(), StatusCode::OK);
    let json = body_json(resp.into_body()).await;
    let configs = json["configs"].as_array().unwrap();
    assert!(configs.is_empty(), "expected empty configs; got: {json}");
}

#[tokio::test]
async fn create_then_get_then_list_then_delete_push_config_round_trip() {
    let (state, store) = test_state_and_store("https://example.com").await;
    let task = store.create_task(None).await.unwrap();
    let task_id = task.id.clone();
    let app = make_app(state);

    // CREATE
    let body = push_config_request_body(&task_id, "cfg-x");
    let resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri(format!("/tasks/{task_id}/push"))
                .header("Content-Type", "application/json")
                .body(Body::from(body.to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert!(
        resp.status().is_success(),
        "create push config should succeed: {}",
        resp.status()
    );

    // GET
    let resp = app
        .clone()
        .oneshot(
            Request::builder()
                .uri(format!("/tasks/{task_id}/push/cfg-x"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let config = body_json(resp.into_body()).await;
    assert_eq!(config["taskId"], *task_id);
    let details = &config["pushNotificationConfig"];
    assert_eq!(details["id"], "cfg-x");
    assert_eq!(details["url"], "https://hook.example.com/notify");

    // LIST
    let resp = app
        .clone()
        .oneshot(
            Request::builder()
                .uri(format!("/tasks/{task_id}/push-list"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let json = body_json(resp.into_body()).await;
    assert_eq!(json, serde_json::json!({ "configs": [config] }));

    // DELETE
    let resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::DELETE)
                .uri(format!("/tasks/{task_id}/push/cfg-x/delete"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert!(resp.status().is_success());

    let resp = app
        .oneshot(
            Request::builder()
                .uri(format!("/tasks/{task_id}/push/cfg-x"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::NOT_FOUND, "gone after DELETE");
}

// ── send_message ────────────────────────────────────────────────────────

#[tokio::test]
async fn send_message_with_invalid_body_returns_400() {
    let app = make_app(make_state("https://example.com").await);
    let resp = app
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/message/send")
                .header("Content-Type", "application/json")
                .body(Body::from("not json"))
                .unwrap(),
        )
        .await
        .unwrap();
    // Axum's Json extractor returns 400 for invalid JSON.
    assert!(
        resp.status().is_client_error(),
        "expected 4xx; got {}",
        resp.status()
    );
}

fn user_message(text: &str) -> serde_json::Value {
    let msg = assistant_a2a_json_schema::types::Message {
        message_id: "m1".to_string(),
        context_id: None,
        task_id: None,
        role: assistant_a2a_json_schema::types::Role::RoleUser,
        parts: vec![assistant_a2a_json_schema::types::Part::text(text)],
        metadata: None,
        extensions: vec![],
        reference_task_ids: vec![],
    };
    serde_json::json!({ "message": serde_json::to_value(&msg).unwrap() })
}

#[tokio::test]
async fn send_message_runs_real_turn_and_returns_agent_reply() {
    let app = make_app(make_state("https://example.com").await);
    let resp = app
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/message/send")
                .header("Content-Type", "application/json")
                .body(Body::from(user_message("hello agent").to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let json = body_json(resp.into_body()).await;
    // The echo orchestrator returns "echo: hello agent" as the final message.
    let final_text = json["task"]["status"]["message"]["parts"][0]["text"]
        .as_str()
        .unwrap_or_default();
    assert!(final_text.contains("echo: hello agent"), "got: {json}");
}

#[tokio::test]
async fn send_message_without_conversations_write_scope_returns_403() {
    use axum::routing::post;

    let state = make_state("https://example.com").await;
    let restricted = AuthContext {
        user_id: "u".into(),
        org_id: "default".into(),
        email: "u@example.com".to_string(),
        space_roles: std::collections::HashMap::from([(
            assistant_core::identity::SpaceId::from("default"),
            assistant_core::identity::Role::Member,
        )]),
        scopes: vec![],
        client_id: assistant_core::auth::API_KEY_CLIENT_ID.to_string(),
    };
    let app = Router::new()
        .route("/message/send", post(send_message))
        .layer(Extension(restricted))
        .with_state(state);

    let resp = app
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/message/send")
                .header("Content-Type", "application/json")
                .body(Body::from(user_message("hi").to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::FORBIDDEN);
}

/// In the packaged install `assistant orchestrator run` runs the turn, so no
/// worker in the web process ever takes the stream's event sink.
#[tokio::test]
async fn send_message_streaming_completes_when_another_process_runs_the_turn() {
    use std::sync::Arc;

    use crate::api::test_helpers::{default_resolver, mount_llm_reply, split_process_state};

    let llm = wiremock::MockServer::start().await;
    mount_llm_reply(&llm, "from afar").await;
    let (web, storage) = split_process_state(&llm.uri()).await;
    let orchestrator = web
        .runtimes
        .get("default", "default")
        .await
        .unwrap()
        .orchestrator
        .clone();
    let state = A2AState {
        spaces: default_resolver(&storage).await,
        backend: Arc::new(super::handlers::test_support::FixedBackend {
            interface: orchestrator,
            task_store: Arc::new(crate::a2a::task_store::InMemoryA2aTaskStore::new()),
        }),
        agent_card: build_default_agent_card("https://example.com"),
        agent_id: "default".to_string(),
    };

    let resp = make_app(state)
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/message/stream")
                .header("Content-Type", "application/json")
                .body(Body::from(user_message("stream please").to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    let bytes = tokio::time::timeout(
        std::time::Duration::from_secs(10),
        resp.into_body().collect(),
    )
    .await
    .expect("the stream must end once the turn completes")
    .unwrap()
    .to_bytes();

    let text = String::from_utf8_lossy(&bytes);
    assert!(text.contains("from afar"), "got: {text}");
    assert!(text.contains("[DONE]"), "missing terminal marker: {text}");
}

#[tokio::test]
async fn send_message_streaming_emits_completed_task() {
    let app = make_app(make_state("https://example.com").await);
    let resp = app
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/message/stream")
                .header("Content-Type", "application/json")
                .body(Body::from(user_message("stream please").to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);

    // Drain the SSE body; it should carry the completed task with the echo
    // answer and a terminal [DONE] marker.
    let bytes = resp.into_body().collect().await.unwrap().to_bytes();
    let text = String::from_utf8_lossy(&bytes);
    assert!(text.contains("echo: stream please"), "got: {text}");
    assert!(text.contains("[DONE]"), "missing terminal marker: {text}");
}
