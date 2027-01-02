//! Which credentials may use the workflow routes.
//!
//! The router and the authentication middleware are the ones the server
//! mounts, so a credential is resolved as a request resolves it.

use std::collections::HashMap;
use std::sync::Arc;

use axum::Router;
use axum::body::Body;
use axum::http::{Method, Request, StatusCode, header};
use http_body_util::BodyExt;
use serde_json::{Value, json};
use tokio::sync::RwLock;
use tower::ServiceExt;

use assistant_auth::api_keys::{self, InMemoryApiKeyStore};
use assistant_auth::jwt::{JwtKeyPair, JwtManager};
use assistant_auth::middleware::AuthState;
use assistant_auth::oauth2::server::InMemoryRefreshTokenStore;
use assistant_core::auth::{ApiKeyRecord, ApiKeyStore as _, AuthContext};
use assistant_core::identity::{Action, OrgId, ResourceKind, Role, Scope, SpaceId, UserId};
use assistant_core::store::{
    InMemoryMembershipStore, InMemoryUserStore, MembershipStore as _, SpaceMembership, User,
    UserStore as _,
};
use assistant_storage::StorageLayer;

use crate::auth::{WebAuthConfig, require_auth, session_router};

use super::test_helpers::default_resolver;
use super::workflows::{WorkflowsApiState, workflows_api_router};

const READ: Scope = scope(ResourceKind::Conversations, Action::Read);
const WRITE: Scope = scope(ResourceKind::Conversations, Action::Write);

const fn scope(resource: ResourceKind, action: Action) -> Scope {
    Scope {
        resource,
        action,
        resource_ids: None,
    }
}

/// One user, a space admin of the `default` space, and the server's workflow
/// routes behind its authentication.
struct Server {
    app: Router,
    keys: Arc<InMemoryApiKeyStore>,
    jwt: Arc<JwtManager>,
}

impl Server {
    async fn start() -> Self {
        let storage = Arc::new(StorageLayer::new_in_memory().await.unwrap());
        let users = Arc::new(InMemoryUserStore::default());
        let memberships = Arc::new(InMemoryMembershipStore::default());
        let now = chrono::DateTime::UNIX_EPOCH;
        users
            .create_user(&User {
                id: UserId::from("alice"),
                org_id: OrgId::from("default"),
                email: "alice@example.test".into(),
                name: "Alice".into(),
                password_hash: String::new(),
                idp_issuer: None,
                idp_subject: None,
                created_at: now,
                updated_at: now,
            })
            .await
            .unwrap();
        memberships
            .add_membership(&SpaceMembership {
                user_id: UserId::from("alice"),
                space_id: SpaceId::from("default"),
                role: Role::SpaceAdmin,
                created_at: now,
            })
            .await
            .unwrap();
        let keys = Arc::new(InMemoryApiKeyStore::new());
        let jwt = Arc::new(JwtManager::new(
            JwtKeyPair::from_secret(b"test-secret-that-is-long-enough!!").unwrap(),
            "https://test.local".into(),
            "https://test.local".into(),
        ));
        let auth = WebAuthConfig {
            auth_state: AuthState {
                jwt_manager: jwt.clone(),
                api_key_store: keys.clone(),
                users,
                memberships,
                refresh_tokens: Arc::new(InMemoryRefreshTokenStore::default()),
                legacy_token: None,
                legacy_context: None,
            },
            secure_cookie: false,
        };
        let state = WorkflowsApiState {
            spaces: default_resolver(&storage).await,
            agent_id: Arc::new(RwLock::new("default".to_string())),
        };
        let app = workflows_api_router()
            .with_state(state)
            .route_layer(axum::middleware::from_fn_with_state(
                auth.clone(),
                require_auth,
            ))
            .merge(session_router().with_state(auth));
        Self { app, keys, jwt }
    }

    /// An API key of the user holding `scopes` and nothing else.
    async fn key(&self, scopes: &[Scope]) -> (&'static str, String) {
        let generated = api_keys::generate_key();
        self.keys
            .store_key(ApiKeyRecord {
                id: uuid::Uuid::new_v4().to_string(),
                user_id: UserId::from("alice"),
                name: "narrow".into(),
                key_hash: generated.key_hash.clone(),
                key_prefix: generated.key_prefix.clone(),
                org_id: OrgId::from("default"),
                space_roles: HashMap::from([(SpaceId::from("default"), Role::SpaceAdmin)]),
                scopes: scopes.to_vec(),
                expires_at: None,
                created_at: chrono::DateTime::UNIX_EPOCH,
            })
            .await
            .unwrap();
        bearer(&generated.plaintext)
    }

    /// The token the app or the CLI gets when the user signs in: no scopes.
    fn signed_in(&self) -> (&'static str, String) {
        let ctx = AuthContext {
            user_id: UserId::from("alice"),
            org_id: OrgId::from("default"),
            email: "alice@example.test".into(),
            space_roles: HashMap::new(),
            scopes: vec![],
            client_id: "webui".into(),
        };
        bearer(&self.jwt.sign(&ctx, "default", "Alice", 0).unwrap())
    }

    async fn send(
        &self,
        credential: &(&'static str, String),
        method: Method,
        uri: &str,
        body: Option<&Value>,
    ) -> (StatusCode, Value) {
        let request = Request::builder()
            .method(method)
            .uri(uri)
            .header(credential.0, &credential.1)
            .header(header::CONTENT_TYPE, "application/json")
            .body(body.map_or_else(Body::empty, |body| Body::from(body.to_string())))
            .unwrap();
        let response = self.app.clone().oneshot(request).await.unwrap();
        let status = response.status();
        let bytes = response.into_body().collect().await.unwrap().to_bytes();
        (
            status,
            serde_json::from_slice(&bytes).unwrap_or(Value::Null),
        )
    }

    /// A workflow with one run, made by the signed-in user.
    async fn workflow_with_a_run(&self) -> (String, String) {
        let user = self.signed_in();
        let (status, workflow) = self
            .send(&user, Method::POST, "/workflows", Some(&code_workflow()))
            .await;
        assert_eq!(status, StatusCode::CREATED, "{workflow}");
        let id = workflow["id"].as_str().unwrap().to_string();
        let uri = format!("/workflows/{id}/test-run");
        let (status, run) = self.send(&user, Method::POST, &uri, None).await;
        assert_eq!(status, StatusCode::OK, "{run}");
        (id, run["run_id"].as_str().unwrap().to_string())
    }

    /// The statuses of every route that saves or starts something.
    async fn changes(
        &self,
        credential: &(&'static str, String),
        id: &str,
    ) -> Vec<(&'static str, StatusCode)> {
        let workflow = code_workflow();
        let routes = [
            ("create", Method::POST, "/workflows".to_string()),
            ("update", Method::PUT, format!("/workflows/{id}")),
            (
                "activate",
                Method::POST,
                format!("/workflows/{id}/activate"),
            ),
            (
                "deactivate",
                Method::POST,
                format!("/workflows/{id}/deactivate"),
            ),
            (
                "test-run",
                Method::POST,
                format!("/workflows/{id}/test-run"),
            ),
            (
                "webhook-secrets",
                Method::GET,
                format!("/workflows/{id}/webhook-secrets"),
            ),
            ("delete", Method::DELETE, format!("/workflows/{id}")),
        ];
        let mut statuses = Vec::new();
        for (name, method, uri) in routes {
            let (status, _) = self.send(credential, method, &uri, Some(&workflow)).await;
            statuses.push((name, status));
        }
        statuses
    }

    /// The statuses of every route that only reads.
    async fn reads(
        &self,
        credential: &(&'static str, String),
        id: &str,
        run: &str,
    ) -> Vec<(String, StatusCode)> {
        let mut statuses = Vec::new();
        for uri in [
            "/workflows".to_string(),
            format!("/workflows/{id}"),
            format!("/workflows/{id}/runs"),
            format!("/workflows/{id}/runs/{run}"),
        ] {
            let (status, _) = self.send(credential, Method::GET, &uri, None).await;
            statuses.push((uri, status));
        }
        statuses
    }
}

fn bearer(token: &str) -> (&'static str, String) {
    ("authorization", format!("Bearer {token}"))
}

fn code_workflow() -> Value {
    json!({
        "name": "code",
        "active": false,
        "graph": {
            "nodes": [
                { "id": "t1", "kind": "trigger", "config": { "type": "manual" } },
                { "id": "a1", "kind": "action", "config": { "type": "code", "code": "result = 1" } },
            ],
            "edges": [{ "from": "t1", "to": "a1" }],
        }
    })
}

#[tokio::test]
async fn a_key_without_conversations_write_changes_and_starts_nothing() {
    let server = Server::start().await;
    let (id, _) = server.workflow_with_a_run().await;

    for scopes in [
        vec![],
        vec![scope(ResourceKind::Personas, Action::Read)],
        vec![READ],
        vec![Scope::restricted(
            ResourceKind::Conversations,
            Action::Write,
            vec!["one".into()],
        )],
    ] {
        let key = server.key(&scopes).await;
        for (route, status) in server.changes(&key, &id).await {
            assert_eq!(status, StatusCode::FORBIDDEN, "{route} with {scopes:?}");
        }
    }
}

#[tokio::test]
async fn a_key_with_conversations_write_may_change_and_start_workflows() {
    let server = Server::start().await;
    let (id, _) = server.workflow_with_a_run().await;
    let key = server.key(&[WRITE]).await;

    for (route, status) in server.changes(&key, &id).await {
        assert!(status.is_success(), "{route}: {status}");
    }
}

#[tokio::test]
async fn reading_workflows_and_their_runs_takes_conversations_read() {
    let server = Server::start().await;
    let (id, run) = server.workflow_with_a_run().await;

    for scopes in [
        vec![],
        vec![scope(ResourceKind::Personas, Action::Read)],
        vec![WRITE],
    ] {
        let key = server.key(&scopes).await;
        for (uri, status) in server.reads(&key, &id, &run).await {
            assert_eq!(status, StatusCode::FORBIDDEN, "{uri} with {scopes:?}");
        }
    }
    let key = server.key(&[READ]).await;
    for (uri, status) in server.reads(&key, &id, &run).await {
        assert_eq!(status, StatusCode::OK, "{uri}");
    }
}

#[tokio::test]
async fn a_signed_in_user_needs_no_scope() {
    let server = Server::start().await;
    let (id, run) = server.workflow_with_a_run().await;
    let user = server.signed_in();

    for (uri, status) in server.reads(&user, &id, &run).await {
        assert_eq!(status, StatusCode::OK, "{uri}");
    }
    for (route, status) in server.changes(&user, &id).await {
        assert!(status.is_success(), "{route}: {status}");
    }
}

#[tokio::test]
async fn a_key_exchanged_for_a_session_cookie_keeps_its_limits() {
    let server = Server::start().await;
    let (id, _) = server.workflow_with_a_run().await;
    let (_, key) = server.key(&[READ]).await;
    let token = key.strip_prefix("Bearer ").unwrap();
    let login = Request::builder()
        .method(Method::POST)
        .uri("/login")
        .header(header::HOST, "test.local")
        .header(header::ORIGIN, "http://test.local")
        .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
        .body(Body::from(format!("token={token}")))
        .unwrap();
    let response = server.app.clone().oneshot(login).await.unwrap();
    let cookie = response.headers()[header::SET_COOKIE].to_str().unwrap();
    let session = ("cookie", cookie.split(';').next().unwrap().to_string());

    for (route, status) in server.changes(&session, &id).await {
        assert_eq!(status, StatusCode::FORBIDDEN, "{route}");
    }
}
