//! The server's routers behind its authentication, and the credentials a
//! client can get from them.

#![cfg(test)]

use std::path::Path;
use std::sync::Arc;

use axum::Router;
use axum::body::Body;
use axum::http::{Method, Request, StatusCode, header};
use axum::response::Response;
use serde_json::{Value, json};
use tower::ServiceExt;
use wiremock::MockServer;

use assistant_auth::api_keys::InMemoryApiKeyStore;
use assistant_auth::jwt::{JwtKeyPair, JwtManager};
use assistant_auth::middleware::AuthState;
use assistant_auth::oauth2::clients::ClientRegistrar;
use assistant_auth::oauth2::device::DeviceCodeManager;
use assistant_auth::oauth2::pkce;
use assistant_auth::oauth2::server::OAuth2Server;
use assistant_core::auth::{ApiKeyStore, AuthContext};
use assistant_core::clock::{Clock as _, SystemClock};
use assistant_core::identity::{OrgId, Role, SpaceId, UserId};
use assistant_core::store::{MembershipStore as _, SpaceMembership, User, UserStore as _};
use assistant_mcp_server::{ListChangeListeners, TaskStore};
use assistant_storage::{OrgStorageLayer, StorageLayer};

use crate::a2a::backend::RuntimeA2aBackend;
use crate::a2a::handlers::A2AState;
use crate::auth::{WebAuthConfig, require_auth, require_same_origin_mutation, session_router};
use crate::mcp::{McpState, mcp_router};
use crate::oauth::oidc_registry::OidcProviderRegistry;
use crate::oauth::oidc_sessions::PendingOidcSessionStore;
use crate::oauth::{OAuthState, oauth_router};
use crate::rate_limit::{RateLimitArgs, RateLimits};

use super::api_keys::{ApiKeysApiState, api_keys_router};
use super::api_router;
use super::test_helpers::{
    TestSpace, body_bytes, default_space, mount_llm_reply, resolver_over, state_for,
};

pub(super) const ISSUER: &str = "http://test.local";
pub(super) const USER: &str = "alice";
/// A second space of the org, in which the user starts without a role.
pub(super) const OTHER_SPACE: &str = "other";
const PASSWORD: &str = "correct horse battery staple";
const REDIRECT: &str = "http://localhost/callback";

/// A request header that authenticates: `Authorization` or `Cookie`.
pub(super) type Credential = (&'static str, String);

pub(super) fn bearer(token: &str) -> Credential {
    ("authorization", format!("Bearer {token}"))
}

/// One user, `alice`, with a password and a role in the `default` space.
pub(super) struct Server {
    app: Router,
    org: Arc<OrgStorageLayer>,
    pub jwt: Arc<JwtManager>,
    _llm: MockServer,
}

impl Server {
    pub async fn start(role: Role) -> Self {
        let llm = MockServer::start().await;
        mount_llm_reply(&llm, "the reply").await;
        let storage = Arc::new(StorageLayer::new_in_memory().await.unwrap());
        let other = TestSpace {
            id: OTHER_SPACE,
            slug: OTHER_SPACE,
            storage: Arc::new(StorageLayer::new_in_memory().await.unwrap()),
            ..default_space(&storage)
        };
        let spaces = [default_space(&storage), other];
        let org = Arc::new(OrgStorageLayer::new_in_memory().await.unwrap());
        let root = Path::new("/nonexistent/assistant-test-root");
        let resolver = resolver_over(org.clone(), root, &spaces).await;
        seed_user(&org).await;
        let api_state = state_for(resolver.clone(), &llm.uri(), &spaces).await;

        let jwt = Arc::new(JwtManager::new(
            JwtKeyPair::generate().unwrap(),
            ISSUER.into(),
            ISSUER.into(),
        ));
        let keys: Arc<dyn ApiKeyStore> = Arc::new(InMemoryApiKeyStore::new());
        let auth = WebAuthConfig {
            auth_state: AuthState {
                jwt_manager: jwt.clone(),
                api_key_store: keys.clone(),
                users: Arc::new(org.user_store()),
                memberships: Arc::new(org.membership_store()),
                refresh_tokens: Arc::new(org.refresh_token_store()),
                legacy_token: None,
                legacy_context: None,
            },
            secure_cookie: false,
        };
        let a2a = A2AState {
            spaces: resolver.clone(),
            backend: Arc::new(RuntimeA2aBackend::new(
                api_state.runtimes.clone(),
                "default".to_string(),
            )),
            agent_card: crate::build_default_agent_card(ISSUER),
            agent_id: "default".to_string(),
        };
        let mcp = McpState {
            auth: auth.auth_state.clone(),
            spaces: resolver,
            runtimes: api_state.runtimes.clone(),
            issuer: ISSUER.into(),
            listeners: ListChangeListeners::default(),
            tasks: TaskStore::default(),
        };
        let protected = Router::new()
            .merge(crate::a2a::protected_router().with_state(a2a))
            .nest(
                "/api",
                api_router()
                    .with_state(api_state)
                    .merge(api_keys_router().with_state(ApiKeysApiState {
                        api_key_store: keys,
                    })),
            )
            .route_layer(axum::middleware::from_fn(require_same_origin_mutation))
            .route_layer(axum::middleware::from_fn_with_state(
                auth.clone(),
                require_auth,
            ));
        let app = session_router()
            .with_state(auth)
            .merge(oauth_router().with_state(oauth_state(&org, jwt.clone())))
            .merge(mcp_router(mcp))
            .merge(protected);
        let server = Self {
            app,
            org,
            jwt,
            _llm: llm,
        };
        server.set_role("default", Some(role)).await;
        server
    }

    /// Make the user hold `role` in `space`, or no role there.
    pub async fn set_role(&self, space: &str, role: Option<Role>) {
        let (user, space) = (UserId::from(USER), SpaceId::from(space));
        let memberships = self.org.membership_store();
        memberships.remove_membership(&user, &space).await.unwrap();
        if let Some(role) = role {
            memberships
                .add_membership(&SpaceMembership {
                    user_id: user,
                    space_id: space,
                    role,
                    created_at: SystemClock.now(),
                })
                .await
                .unwrap();
        }
    }

    /// The session cookie `/login` gives for `token`.
    pub async fn session(&self, token: &str) -> Credential {
        let response = self.form("/login", &[("token", token)]).await;
        let cookie = response.headers()[header::SET_COOKIE].to_str().unwrap();
        ("cookie", cookie.split(';').next().unwrap().to_string())
    }

    pub async fn send(&self, request: Request<Body>) -> Response {
        self.app.clone().oneshot(request).await.unwrap()
    }

    /// `method uri` as `credential`, with a JSON body if there is one.
    pub async fn call(
        &self,
        credential: &Credential,
        method: Method,
        uri: &str,
        body: Option<&Value>,
    ) -> (StatusCode, String) {
        let request = Request::builder()
            .method(method)
            .uri(uri)
            .header(credential.0, &credential.1)
            .header(header::HOST, "test.local")
            .header(header::ORIGIN, ISSUER)
            .header(header::CONTENT_TYPE, "application/json")
            .body(body.map_or_else(Body::empty, |body| Body::from(body.to_string())))
            .unwrap();
        let response = self.send(request).await;
        let status = response.status();
        let bytes = body_bytes(response.into_body()).await;
        (status, String::from_utf8_lossy(&bytes).into_owned())
    }

    /// Post a form to a public endpoint.
    pub async fn form(&self, uri: &str, fields: &[(&str, &str)]) -> Response {
        let form = url::form_urlencoded::Serializer::new(String::new())
            .extend_pairs(fields)
            .finish();
        let request = Request::builder()
            .method(Method::POST)
            .uri(uri)
            .header(header::HOST, "test.local")
            .header(header::ORIGIN, ISSUER)
            .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
            .body(Body::from(form))
            .unwrap();
        self.send(request).await
    }

    /// Register an OAuth client with `metadata` added to the request.
    pub async fn register(&self, metadata: Value) -> Value {
        let mut registration = json!({
            "client_name": "third party",
            "redirect_uris": [REDIRECT],
            "grant_types": ["authorization_code"],
            "response_types": ["code"],
        });
        if let (Some(into), Some(extra)) = (registration.as_object_mut(), metadata.as_object()) {
            into.extend(extra.clone());
        }
        let request = Request::builder()
            .method(Method::POST)
            .uri("/oauth/register")
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(registration.to_string()))
            .unwrap();
        let response = self.send(request).await;
        assert_eq!(response.status(), StatusCode::CREATED);
        json_of(response).await
    }

    /// The access token a newly registered client gets when the user signs in,
    /// for the web API or for `resource`.
    pub async fn sign_in(&self, resource: Option<&str>) -> String {
        let client = self.register(json!({})).await;
        let client_id = client["client_id"].as_str().unwrap();
        let verifier = pkce::generate_verifier();
        let challenge = pkce::challenge_from_verifier(&verifier);
        let mut fields = vec![
            ("org", "default"),
            ("email", "alice@example.test"),
            ("password", PASSWORD),
            ("client_id", client_id),
            ("redirect_uri", REDIRECT),
            ("code_challenge", challenge.as_str()),
            ("code_challenge_method", "S256"),
        ];
        fields.extend(resource.map(|resource| ("resource", resource)));
        let response = self.form("/oauth/authorize", &fields).await;
        let location = response.headers()[header::LOCATION].to_str().unwrap();
        let code = url::Url::parse(location)
            .unwrap()
            .query_pairs()
            .find(|(name, _)| name == "code")
            .map(|(_, code)| code.into_owned())
            .unwrap();
        let response = self
            .form(
                "/oauth/token",
                &[
                    ("grant_type", "authorization_code"),
                    ("code", &code),
                    ("client_id", client_id),
                    ("redirect_uri", REDIRECT),
                    ("code_verifier", &verifier),
                ],
            )
            .await;
        assert_eq!(response.status(), StatusCode::OK);
        let token = json_of(response).await;
        token["access_token"].as_str().unwrap().to_string()
    }

    pub async fn signed_in(&self) -> Credential {
        bearer(&self.sign_in(None).await)
    }

    /// An API key holding `scopes`, created by the signed-in user.
    pub async fn api_key(&self, scopes: &[&str]) -> String {
        let user = self.signed_in().await;
        let body = json!({ "name": "key", "scopes": scopes });
        let (status, created) = self
            .call(&user, Method::POST, "/api/users/me/api-keys", Some(&body))
            .await;
        assert_eq!(status, StatusCode::CREATED, "{created}");
        let created: Value = serde_json::from_str(&created).unwrap();
        created["plaintext"].as_str().unwrap().to_string()
    }

    /// A token this server signs for the API audience, with any claims.
    pub fn forge(&self, ctx: &AuthContext) -> Credential {
        bearer(&self.jwt.sign(ctx, "default", "Alice", 0).unwrap())
    }
}

pub(super) async fn json_of(response: Response) -> Value {
    serde_json::from_slice(&body_bytes(response.into_body()).await).unwrap()
}

async fn seed_user(org: &OrgStorageLayer) {
    let now = SystemClock.now();
    org.user_store()
        .create_user(&User {
            id: UserId::from(USER),
            org_id: OrgId::from("default"),
            email: "alice@example.test".into(),
            name: "Alice".into(),
            password_hash: assistant_auth::password::hash_password(PASSWORD).unwrap(),
            idp_issuer: None,
            idp_subject: None,
            created_at: now,
            updated_at: now,
        })
        .await
        .unwrap();
}

fn oauth_state(org: &Arc<OrgStorageLayer>, jwt_manager: Arc<JwtManager>) -> OAuthState {
    OAuthState {
        oauth2_server: Arc::new(OAuth2Server::new(
            Arc::new(org.auth_code_store()),
            Arc::new(org.refresh_token_store()),
        )),
        jwt_manager,
        client_registrar: Arc::new(ClientRegistrar::new(Arc::new(org.client_store()))),
        device_manager: Arc::new(DeviceCodeManager::new(
            Arc::new(org.device_code_store()),
            format!("{ISSUER}/oauth/device/verify"),
        )),
        org_storage: org.clone(),
        issuer: ISSUER.into(),
        secure_cookie: false,
        oidc: Arc::new(OidcProviderRegistry::new(
            org.clone(),
            Arc::new(assistant_core::integrations::SecretBox::from_key([7; 32])),
        )),
        oidc_sessions: Arc::new(PendingOidcSessionStore::new(
            std::time::Duration::from_secs(300),
        )),
        rate_limits: Arc::new(RateLimits::new(
            Arc::new(SystemClock),
            &RateLimitArgs {
                auth_rate_limit_per_minute: 1000,
                register_rate_limit_per_hour: 1000,
                login_max_failures: 100,
                trust_forwarded_for: false,
            },
        )),
    }
}
