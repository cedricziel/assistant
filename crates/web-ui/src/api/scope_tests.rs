//! Who may post in a conversation: the role limits everybody, scopes limit
//! API keys and any other credential that carries some.

#![cfg(test)]

use axum::body::Body;
use axum::http::{Method, Request, StatusCode, header};
use serde_json::{Value, json};
use uuid::Uuid;

use assistant_core::auth::AuthContext;
use assistant_core::identity::{Action, OrgId, ResourceKind, Role, Scope, UserId};

use super::test_server::{Credential, ISSUER, Server, USER, bearer, json_of};

const WRITE: &str = "conversations:write";

/// The status of every route that posts into a conversation or changes which
/// of its messages are active. The ids name nothing, so a caller who may post
/// gets past the check and finds no conversation.
async fn posting(server: &Server, credential: &Credential) -> Vec<(String, StatusCode)> {
    let id = Uuid::new_v4();
    let conversation = format!("/api/conversations/{id}");
    let message = format!("{conversation}/messages/{id}");
    let app = format!("{conversation}/tool-calls/{id}/app");
    let a2a = json!({ "message": {
        "messageId": id, "role": "ROLE_USER", "parts": [{ "text": "hi" }],
    }});
    let routes = [
        (
            Method::POST,
            format!("{conversation}/messages"),
            json!({ "message": "hi" }),
        ),
        (
            Method::POST,
            format!("{message}/edit"),
            json!({ "message": "hi" }),
        ),
        (Method::POST, format!("{message}/regenerate"), json!({})),
        (
            Method::POST,
            format!("{conversation}/switch-branch"),
            json!({ "message_id": id }),
        ),
        (
            Method::PUT,
            format!("{message}/feedback"),
            json!({ "rating": "up" }),
        ),
        (Method::DELETE, format!("{message}/feedback"), json!({})),
        (
            Method::POST,
            "/api/quick-message".into(),
            json!({ "message": "" }),
        ),
        (
            Method::POST,
            format!("{conversation}/turns/{id}/interactions/{id}/respond"),
            json!({}),
        ),
        (
            Method::POST,
            format!("{app}/tools-call"),
            json!({ "name": "x" }),
        ),
        (
            Method::POST,
            format!("{app}/resources-read"),
            json!({ "uri": "ui://x" }),
        ),
        (Method::POST, "/message/send".into(), a2a.clone()),
        (Method::POST, "/message/stream".into(), a2a),
    ];
    let mut statuses = Vec::new();
    for (method, uri, body) in routes {
        let (status, _) = server.call(credential, method, &uri, Some(&body)).await;
        statuses.push((uri, status));
    }

    let voice = format!("{conversation}/voice");
    let request = Request::builder()
        .method(Method::POST)
        .uri(&voice)
        .header(credential.0, &credential.1)
        .header(header::HOST, "test.local")
        .header(header::ORIGIN, ISSUER)
        .header(header::CONTENT_TYPE, "multipart/form-data; boundary=b")
        .body(Body::from("--b--\r\n"))
        .unwrap();
    statuses.push((voice, server.send(request).await.status()));
    statuses
}

async fn assert_may_not_post(server: &Server, credential: &Credential, who: &str) {
    for (uri, status) in posting(server, credential).await {
        assert_eq!(status, StatusCode::FORBIDDEN, "{who}: {uri}");
    }
}

async fn assert_may_post(server: &Server, credential: &Credential, who: &str) {
    for (uri, status) in posting(server, credential).await {
        assert!(
            !matches!(status, StatusCode::FORBIDDEN | StatusCode::UNAUTHORIZED),
            "{who}: {uri} answered {status}"
        );
    }
}

#[tokio::test]
async fn a_signed_in_member_posts_a_message_and_gets_a_reply() {
    let server = Server::start(Role::Member).await;
    let member = server.signed_in().await;
    let (status, created) = server
        .call(
            &member,
            Method::POST,
            "/api/conversations",
            Some(&json!({})),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{created}");
    let created: Value = serde_json::from_str(&created).unwrap();

    let uri = format!(
        "/api/conversations/{}/messages",
        created["id"].as_str().unwrap()
    );
    let (status, stream) = server
        .call(
            &member,
            Method::POST,
            &uri,
            Some(&json!({ "message": "hi" })),
        )
        .await;

    assert_eq!(status, StatusCode::OK, "{stream}");
    assert!(stream.contains("the reply"), "{stream}");
}

#[tokio::test]
async fn a_signed_in_member_may_post_everywhere() {
    let server = Server::start(Role::Member).await;
    let member = server.signed_in().await;

    assert_may_post(&server, &member, "member").await;
}

#[tokio::test]
async fn a_viewer_may_not_post() {
    let server = Server::start(Role::Viewer).await;
    let viewer = server.signed_in().await;

    assert_may_not_post(&server, &viewer, "viewer").await;
}

#[tokio::test]
async fn a_key_posts_only_with_conversations_write() {
    let server = Server::start(Role::Member).await;
    for scopes in [&[][..], &["conversations:read"], &["personas:read"]] {
        let key = bearer(&server.api_key(scopes).await);
        assert_may_not_post(&server, &key, &format!("key with {scopes:?}")).await;
    }

    let key = bearer(&server.api_key(&[WRITE]).await);
    assert_may_post(&server, &key, "key with write").await;
}

#[tokio::test]
async fn a_token_that_carries_scopes_stays_limited_to_them() {
    let server = Server::start(Role::Member).await;
    let scoped = server.forge(&AuthContext {
        user_id: UserId::from(USER),
        org_id: OrgId::from("default"),
        email: "alice@example.test".into(),
        space_roles: Default::default(),
        scopes: vec![Scope::new(ResourceKind::Mcp, Action::Execute)],
        client_id: "cid_other".into(),
    });

    assert_may_not_post(&server, &scoped, "scoped token").await;
    let (status, body) = server
        .call(
            &scoped,
            Method::POST,
            "/api/users/me/api-keys",
            Some(&json!({ "name": "wider", "scopes": [WRITE] })),
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{body}");
}

#[tokio::test]
async fn an_mcp_token_is_refused_by_the_rest_api() {
    let server = Server::start(Role::Member).await;
    let token = server.sign_in(Some(&format!("{ISSUER}/mcp"))).await;
    let mcp = bearer(&token);

    for (uri, status) in posting(&server, &mcp).await {
        assert_eq!(status, StatusCode::UNAUTHORIZED, "{uri}");
    }
    for uri in ["/api/conversations", "/api/users/me/api-keys"] {
        let (status, _) = server.call(&mcp, Method::GET, uri, None).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED, "{uri}");
    }
    let login = server.form("/login", &[("token", token.as_str())]).await;
    assert!(!login.headers().contains_key(header::SET_COOKIE));
}

#[tokio::test]
async fn the_mcp_endpoint_still_takes_only_mcp_credentials() {
    let server = Server::start(Role::Member).await;
    let initialize = |credential: Credential| {
        let body = json!({
            "jsonrpc": "2.0", "id": 1, "method": "initialize",
            "params": {
                "protocolVersion": "2025-11-25",
                "capabilities": {},
                "clientInfo": { "name": "test", "version": "0" },
            },
        });
        Request::builder()
            .method(Method::POST)
            .uri("/mcp")
            .header(credential.0, credential.1)
            .header(header::HOST, "test.local")
            .header(header::CONTENT_TYPE, "application/json")
            .header(header::ACCEPT, "application/json, text/event-stream")
            .body(Body::from(body.to_string()))
            .unwrap()
    };
    let mcp = bearer(&server.sign_in(Some(&format!("{ISSUER}/mcp"))).await);
    let signed_in = server.signed_in().await;
    let key = bearer(&server.api_key(&[WRITE]).await);

    for (who, credential, expected) in [
        ("MCP token", mcp, StatusCode::OK),
        ("sign-in token", signed_in, StatusCode::UNAUTHORIZED),
        ("key without mcp:execute", key, StatusCode::FORBIDDEN),
    ] {
        let status = server.send(initialize(credential)).await.status();
        assert_eq!(status, expected, "{who}");
    }
}

#[tokio::test]
async fn a_client_cannot_choose_the_id_that_marks_an_api_key() {
    let server = Server::start(Role::Member).await;

    let client = server.register(json!({ "client_id": "api_key" })).await;
    let client_id = client["client_id"].as_str().unwrap();
    assert!(client_id.starts_with("cid_"), "{client_id}");

    let response = server
        .form("/oauth/device", &[("client_id", "api_key")])
        .await;
    assert_eq!(response.status(), StatusCode::BAD_REQUEST);

    let response = server.form("/oauth/device", &[("client_id", "cli")]).await;
    let device = json_of(response).await;
    let response = server
        .form(
            "/oauth/token",
            &[
                ("grant_type", "urn:ietf:params:oauth:grant-type:device_code"),
                ("device_code", device["device_code"].as_str().unwrap()),
                ("client_id", "api_key"),
            ],
        )
        .await;
    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    assert_eq!(json_of(response).await["error"], "invalid_client");
}
