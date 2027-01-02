//! A session cookie made from an API key has no more than the key: in each
//! space the lower of the key's role and the user's membership.

#![cfg(test)]

use axum::body::Body;
use axum::http::{Method, Request, StatusCode, header};
use serde_json::json;

use assistant_core::identity::Role;

use super::test_server::{Credential, OTHER_SPACE, Server, bearer};

/// Whether `credential` may post in `space`: a quick message without text is
/// refused for its content (400) only after the caller passed every check.
async fn may_post(server: &Server, credential: &Credential, space: &str) -> bool {
    let request = Request::builder()
        .method(Method::POST)
        .uri("/api/quick-message")
        .header(credential.0, &credential.1)
        .header(header::HOST, "test.local")
        .header(header::ORIGIN, "http://test.local")
        .header("X-Space-Id", space)
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(json!({ "message": "" }).to_string()))
        .unwrap();
    match server.send(request).await.status() {
        StatusCode::BAD_REQUEST => true,
        StatusCode::FORBIDDEN => false,
        other => panic!("unexpected status {other}"),
    }
}

/// A key that may write, made while the user holds `role` in `default`, and
/// the session cookie for it.
async fn key_and_session(server: &Server, role: Role) -> (String, Credential) {
    server.set_role("default", Some(role)).await;
    let key = server.api_key(&["conversations:write"]).await;
    let session = server.session(&key).await;
    (key, session)
}

#[tokio::test]
async fn a_session_keeps_the_role_of_its_key_when_the_user_gains_one() {
    let server = Server::start(Role::Viewer).await;
    let (key, session) = key_and_session(&server, Role::Viewer).await;
    server.set_role("default", Some(Role::Member)).await;
    let later_session = server.session(&key).await;

    assert!(
        !may_post(&server, &bearer(&key), "default").await,
        "the key"
    );
    assert!(!may_post(&server, &session, "default").await);
    assert!(!may_post(&server, &later_session, "default").await);
    let signed_in = server.signed_in().await;
    assert!(may_post(&server, &signed_in, "default").await, "control");
}

#[tokio::test]
async fn a_session_follows_the_user_down_and_loses_a_space_they_leave() {
    let server = Server::start(Role::Member).await;
    let (_, session) = key_and_session(&server, Role::Member).await;
    assert!(may_post(&server, &session, "default").await);

    server.set_role("default", Some(Role::Viewer)).await;
    assert!(!may_post(&server, &session, "default").await, "demoted");

    server.set_role("default", None).await;
    assert!(!may_post(&server, &session, "default").await, "removed");
}

#[tokio::test]
async fn a_session_has_no_space_its_key_does_not_name() {
    let server = Server::start(Role::Member).await;
    let (key, session) = key_and_session(&server, Role::Member).await;
    server.set_role(OTHER_SPACE, Some(Role::Member)).await;

    assert!(!may_post(&server, &bearer(&key), OTHER_SPACE).await, "key");
    assert!(!may_post(&server, &session, OTHER_SPACE).await);
    let signed_in = server.signed_in().await;
    assert!(may_post(&server, &signed_in, OTHER_SPACE).await, "control");
}

#[tokio::test]
async fn the_cap_survives_using_the_session_as_a_token() {
    let server = Server::start(Role::Viewer).await;
    let (_, session) = key_and_session(&server, Role::Viewer).await;
    server.set_role("default", Some(Role::Member)).await;
    let token = session.1.split_once('=').unwrap().1;

    assert!(
        !may_post(&server, &bearer(token), "default").await,
        "bearer"
    );
    let renewed = server.session(token).await;
    assert!(!may_post(&server, &renewed, "default").await, "renewed");
}
