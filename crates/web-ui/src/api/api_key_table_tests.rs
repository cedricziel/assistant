//! An API key's life through the server's routers and the migrated `org.db`.

#![cfg(test)]

use axum::http::{Method, StatusCode};
use serde_json::{Value, json};

use assistant_core::identity::Role;

use super::test_server::{Server, bearer};

const KEYS: &str = "/api/users/me/api-keys";

#[tokio::test]
async fn a_key_is_created_listed_used_and_revoked() {
    let server = Server::start(Role::Member).await;
    let user = server.signed_in().await;

    let body = json!({ "name": "ci", "scopes": ["conversations:write"] });
    let (status, created) = server.call(&user, Method::POST, KEYS, Some(&body)).await;
    assert_eq!(status, StatusCode::CREATED, "{created}");
    let created: Value = serde_json::from_str(&created).unwrap();

    let (status, listed) = server.call(&user, Method::GET, KEYS, None).await;
    assert_eq!(status, StatusCode::OK, "{listed}");
    let listed: Value = serde_json::from_str(&listed).unwrap();
    assert_eq!(listed[0]["id"], created["id"]);
    assert_eq!(listed[0]["scopes"], json!(["conversations:write"]));

    let key = bearer(created["plaintext"].as_str().unwrap());
    let message = json!({ "message": "hi" });
    let (status, reply) = server
        .call(&key, Method::POST, "/api/quick-message", Some(&message))
        .await;
    assert_eq!(status, StatusCode::CREATED, "{reply}");

    let uri = format!("{KEYS}/{}", created["id"].as_str().unwrap());
    let (status, _) = server.call(&user, Method::DELETE, &uri, None).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (status, _) = server
        .call(&key, Method::GET, "/api/conversations", None)
        .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
}
