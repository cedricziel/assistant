//! Authentication middleware for the web UI.
//!
//! Resolves an [`AuthContext`] from incoming requests using (in order):
//!
//! 1. `Authorization: Bearer <JWT>` — validated by [`JwtManager`]
//! 2. Session cookie containing a JWT
//! 3. `Authorization: Bearer <api_key>` — resolved via the API key store
//! 4. `Authorization: Bearer <legacy_token>` — backward-compatible static token
//!
//! `GET /api/conversations/stream` also takes the bearer token as
//! `?access_token=`, because the browser's `EventSource` cannot send headers.
//!
//! The resolved [`AuthContext`] is injected as an [`Extension`] so all
//! downstream handlers can extract it.
//!
//! The legacy token (`ASSISTANT_WEB_TOKEN`) is supported as a migration bridge:
//! it maps to a default org-admin context so existing single-user deployments
//! continue to work without reconfiguration.

use axum::Form;
use axum::Router;
use axum::body::Body;
use axum::extract::{Request, State};
use axum::http::header::{AUTHORIZATION, COOKIE, HOST, LOCATION, ORIGIN, REFERER, SET_COOKIE};
use axum::http::{HeaderMap, HeaderName, Method, StatusCode};
use axum::middleware::Next;
use axum::response::{Html, IntoResponse, Redirect, Response};
use axum::routing::{get, post};
use serde::Deserialize;

use assistant_auth::api_keys;
use assistant_auth::middleware::{AuthState, SessionError};
use assistant_auth::session::revoke_sessions;
use assistant_core::auth::AuthContext;

// -- Configuration ----------------------------------------------------------

/// Session cookie name.
const SESSION_COOKIE: &str = "assistant_session";

/// The only route that accepts [`ACCESS_TOKEN_QUERY_PARAM`]. URLs end up in
/// logs and browser history, so the exception stays this narrow.
const QUERY_TOKEN_PATH: &str = "/api/conversations/stream";

const ACCESS_TOKEN_QUERY_PARAM: &str = "access_token";

/// Shared authentication configuration for the web UI.
///
/// Wraps [`AuthState`] (JWT + API key + legacy token resolution) and adds
/// web-specific settings like cookie attributes.
#[derive(Clone)]
pub struct WebAuthConfig {
    /// Auth state for token resolution (JWT, API key, legacy).
    pub auth_state: AuthState,
    /// When `true`, the `Secure` attribute is added to session cookies.
    pub secure_cookie: bool,
}

/// Request extension set by [`require_auth`] when the request authenticated
/// with a validated `Authorization: Bearer` token (as opposed to a cookie).
///
/// Bearer tokens are not ambient credentials, so only these requests are
/// exempt from the same-origin check.
#[derive(Clone, Copy)]
struct BearerAuthenticated;

// -- Token resolution -------------------------------------------------------

/// `org.db` could not be read, so a credential cannot be checked.
struct AuthUnavailable;

/// Map a failed session check: a rejected credential falls through to the next
/// resolution step, an unreadable `org.db` stops the request.
fn session_outcome(
    result: Result<AuthContext, SessionError>,
) -> Result<Option<AuthContext>, AuthUnavailable> {
    match result {
        Ok(ctx) => Ok(Some(ctx)),
        Err(SessionError::Rejected) => Ok(None),
        Err(SessionError::Unavailable(e)) => {
            tracing::error!("session check failed: {e:#}");
            Err(AuthUnavailable)
        }
    }
}

fn auth_unavailable() -> Response {
    (
        StatusCode::SERVICE_UNAVAILABLE,
        "Authentication unavailable",
    )
        .into_response()
}

/// Try to resolve an [`AuthContext`] from a bearer token string.
///
/// Resolution order: JWT → API key → legacy token. JWTs and API keys are
/// checked against `org.db`, see [`AuthState::authenticate_jwt`].
async fn resolve_bearer(
    auth: &AuthState,
    token: &str,
) -> Result<Option<AuthContext>, AuthUnavailable> {
    // 1. Try JWT.
    if let Some(ctx) = session_outcome(auth.authenticate_jwt(token).await)? {
        return Ok(Some(ctx));
    }

    // 2. Try API key.
    if token.starts_with("ask_live_")
        && let Ok(ctx) = api_keys::resolve_key(token, auth.api_key_store.as_ref()).await
    {
        return session_outcome(auth.bind_api_key(ctx).await);
    }

    // 3. Try legacy token.
    if let Some(ref legacy) = auth.legacy_token
        && assistant_auth::constant_time::eq(token, legacy)
        && let Some(ref ctx) = auth.legacy_context
    {
        return Ok(Some(ctx.clone()));
    }

    Ok(None)
}

// -- Middleware --------------------------------------------------------------

/// Axum middleware that enforces authentication on every matched route.
///
/// Resolves an [`AuthContext`] from Bearer tokens or session cookies and
/// inserts it as an [`Extension<AuthContext>`] for downstream handlers.
///
/// Unauthenticated browser requests are redirected to `/login`.
/// Unauthenticated API requests receive `401 Unauthorized`.
pub async fn require_auth(
    State(config): State<WebAuthConfig>,
    mut request: Request,
    next: Next,
) -> Response {
    let auth = config.auth_state.clone();

    // Extract bearer token and session cookie JWT before any async work,
    // so we hold only owned values across .await points.
    let bearer_token: Option<String> = bearer_token(request.headers())
        .map(str::to_owned)
        .or_else(|| query_token(&request));

    let cookie_jwt: Option<String> = request
        .headers()
        .get(COOKIE)
        .and_then(|h| h.to_str().ok())
        .and_then(|cookies| extract_cookie(cookies, SESSION_COOKIE))
        .map(|s| s.to_string());

    // 1. Check the bearer token.
    if let Some(ref token) = bearer_token {
        match resolve_bearer(&auth, token).await {
            Ok(Some(ctx)) => {
                request.extensions_mut().insert(ctx);
                request.extensions_mut().insert(BearerAuthenticated);
                return next.run(request).await;
            }
            Ok(None) => {}
            Err(AuthUnavailable) => return auth_unavailable(),
        }
    }

    // 2. Check session cookie for a JWT.
    if let Some(ref jwt) = cookie_jwt {
        match session_outcome(auth.authenticate_jwt(jwt).await) {
            Ok(Some(ctx)) => {
                request.extensions_mut().insert(ctx);
                return next.run(request).await;
            }
            Ok(None) => {}
            Err(AuthUnavailable) => return auth_unavailable(),
        }
    }

    // 3. Not authenticated — decide response type.
    let accepts_html = request
        .headers()
        .get("accept")
        .and_then(|v| v.to_str().ok())
        .map(|v| v.contains("text/html"))
        .unwrap_or(false);

    if accepts_html {
        Redirect::to("/login").into_response()
    } else {
        (
            StatusCode::UNAUTHORIZED,
            [("WWW-Authenticate", "Bearer")],
            "Unauthorized",
        )
            .into_response()
    }
}

/// Middleware that enforces same-origin checks for cookie-authenticated mutations.
///
/// Browser CSRF relies on ambient cookies on cross-site requests. For state-changing
/// methods we reject requests whose `Origin`/`Referer` do not match `Host`.
/// Requests that [`require_auth`] authenticated with a validated Bearer token
/// are exempt; a bare `Authorization: Bearer` prefix is not enough.
pub async fn require_same_origin_mutation(request: Request, next: Next) -> Response {
    match *request.method() {
        Method::GET | Method::HEAD | Method::OPTIONS => return next.run(request).await,
        _ => {}
    }

    if request.extensions().get::<BearerAuthenticated>().is_some() {
        return next.run(request).await;
    }

    if !is_same_origin(request.headers(), &[ORIGIN, REFERER]) {
        return (StatusCode::FORBIDDEN, "Forbidden").into_response();
    }

    next.run(request).await
}

/// The token of an `Authorization: Bearer` header.
pub(crate) fn bearer_token(headers: &HeaderMap) -> Option<&str> {
    headers
        .get(AUTHORIZATION)
        .and_then(|h| h.to_str().ok())
        .and_then(|v| v.strip_prefix("Bearer "))
        .map(str::trim)
}

/// The `?access_token=` of a request to [`QUERY_TOKEN_PATH`].
fn query_token(request: &Request) -> Option<String> {
    if request.method() != Method::GET || request.uri().path() != QUERY_TOKEN_PATH {
        return None;
    }
    url::form_urlencoded::parse(request.uri().query()?.as_bytes())
        .find(|(name, _)| name == ACCESS_TOKEN_QUERY_PARAM)
        .map(|(_, token)| token.into_owned())
}

/// Whether the host named by the first parseable header of `sources` equals
/// the request's `Host`. A request without `Host` or without any parseable
/// source is not same-origin.
pub(crate) fn is_same_origin(headers: &HeaderMap, sources: &[HeaderName]) -> bool {
    let Some(host) = headers.get(HOST).and_then(|h| h.to_str().ok()) else {
        return false;
    };
    sources
        .iter()
        .find_map(|name| {
            headers
                .get(name)
                .and_then(|value| value.to_str().ok())
                .and_then(parse_host_from_url)
        })
        .is_some_and(|source| source.eq_ignore_ascii_case(host))
}

// -- Login page -------------------------------------------------------------

fn login_html(error: Option<&str>) -> Html<String> {
    let error_block = match error {
        Some(msg) => {
            format!(r#"<div class="login-error" id="login-error" role="alert">{msg}</div>"#)
        }
        None => String::new(),
    };
    Html(format!(
        r#"<!doctype html>
<html lang="en">
<head>
  <meta charset="utf-8"/>
  <meta name="viewport" content="width=device-width, initial-scale=1"/>
  <title>Login - Assistant</title>
  <style>
    body{{margin:0;background:#030712;color:#e5e9f0;font-family:system-ui,sans-serif}}
    .login-container{{display:flex;align-items:center;justify-content:center;min-height:100vh;padding:2rem}}
    .login-card{{background:#0a1628;border:1px solid #0b1b32;border-radius:12px;padding:2.5rem;width:100%;max-width:400px}}
    .login-brand p{{text-transform:uppercase;letter-spacing:.2em;color:#7aa2ff;margin:0 0 .2rem;font-size:.75rem}}
    .login-brand h2{{margin:0;color:#e5e9f0}}
    .login-error{{background:rgba(239,68,68,.15);border:1px solid rgba(239,68,68,.3);color:#fca5a5;padding:.75rem 1rem;border-radius:8px;margin-bottom:1.5rem;font-size:.9rem}}
    .login-form{{display:flex;flex-direction:column;gap:.75rem;margin-top:1.5rem}}
    .login-form label{{font-size:.85rem;color:#8aa5d8;text-transform:uppercase;letter-spacing:.08em}}
    .login-form input{{background:#030712;border:1px solid #1a2744;border-radius:8px;padding:.7rem 1rem;color:#e5e9f0;font-size:1rem;outline:none}}
    .login-form input:focus{{border-color:#6ec6ff}}
    .login-form button{{background:#2563eb;color:#fff;border:none;border-radius:8px;padding:.7rem;font-size:1rem;cursor:pointer;margin-top:.5rem}}
    .login-form button:hover{{background:#1d4ed8}}
  </style>
</head>
<body>
  <div class="login-container">
    <div class="login-card">
      <div class="login-brand"><p>assistant</p><h2>Agent Manager</h2></div>
      {error_block}
      <form method="POST" action="/login" class="login-form">
        <label for="token">Auth Token</label>
        <input type="password" id="token" name="token" placeholder="Enter your token" required autofocus/>
        <button type="submit">Sign in</button>
      </form>
    </div>
  </div>
</body>
</html>"#
    ))
}

/// Browser session routes for Flutter sign-in, token submission and logout.
///
/// Mutations are same-origin only: the login POST would otherwise allow
/// login CSRF and logout would let any site end the session.
pub fn session_router() -> Router<WebAuthConfig> {
    Router::new()
        .route(
            "/login",
            get(crate::flutter_assets::flutter_handler).post(login_submit),
        )
        .route("/logout", post(logout))
        .route_layer(axum::middleware::from_fn(require_same_origin_mutation))
}

/// `POST /login` — validate the submitted token and set a session cookie (JWT).
#[derive(Deserialize)]
pub(crate) struct LoginForm {
    token: String,
}

pub(crate) async fn login_submit(
    State(config): State<WebAuthConfig>,
    Form(form): Form<LoginForm>,
) -> Response {
    let auth = &config.auth_state;

    // Resolve the token (could be a legacy token, JWT, or API key).
    let ctx = match resolve_bearer(auth, &form.token).await {
        Ok(ctx) => ctx,
        Err(AuthUnavailable) => return login_html(Some("Internal error.")).into_response(),
    };

    match ctx {
        Some(ctx) => {
            // Sign a session JWT for the cookie using the resolved context's identity.
            let display = if ctx.email.is_empty() {
                ctx.user_id.to_string()
            } else {
                ctx.email.clone()
            };
            // A session JWT is bound to a user row; identities without one
            // (the legacy static token) cannot hold a cookie session.
            let token_version = match auth.users.session_state(&ctx.user_id).await {
                Ok(Some(session)) => session.token_version,
                Ok(None) => return login_html(Some("Invalid token.")).into_response(),
                Err(_) => return login_html(Some("Internal error.")).into_response(),
            };
            let jwt =
                match auth
                    .jwt_manager
                    .sign(&ctx, ctx.org_id.as_ref(), &display, token_version)
                {
                    Ok(t) => t,
                    Err(_) => return login_html(Some("Internal error.")).into_response(),
                };

            let ttl = auth.jwt_manager.access_ttl_secs();
            let secure = if config.secure_cookie { "; Secure" } else { "" };
            let cookie = format!(
                "{}={}; HttpOnly; SameSite=Lax; Path=/; Max-Age={}{}",
                SESSION_COOKIE, jwt, ttl, secure,
            );
            redirect_with_cookie("/", &cookie)
        }
        None => login_html(Some("Invalid token.")).into_response(),
    }
}

/// `POST /logout` — end the caller's sessions, clear the session cookie and
/// redirect to login.
///
/// Sessions are revoked server-side (see [`revoke_sessions`]), so the old
/// cookie JWT is worthless even if it was copied elsewhere. A missing or
/// invalid cookie still logs out cleanly.
pub async fn logout(State(config): State<WebAuthConfig>, headers: HeaderMap) -> Response {
    let auth = &config.auth_state;
    let session_jwt = headers
        .get(COOKIE)
        .and_then(|h| h.to_str().ok())
        .and_then(|cookies| extract_cookie(cookies, SESSION_COOKIE));
    if let Some(jwt) = session_jwt
        && let Ok(ctx) = auth.authenticate_jwt(jwt).await
        && let Err(e) = revoke_sessions(
            auth.users.as_ref(),
            auth.refresh_tokens.as_ref(),
            &ctx.user_id,
        )
        .await
    {
        tracing::error!(user_id = %ctx.user_id, "logout failed to revoke sessions: {e:#}");
    }

    let secure = if config.secure_cookie { "; Secure" } else { "" };
    let cookie = format!(
        "{}=; HttpOnly; SameSite=Lax; Path=/; Max-Age=0{}",
        SESSION_COOKIE, secure,
    );
    redirect_with_cookie("/login", &cookie)
}

/// Build a 303 See-Other response that sets a cookie and redirects to `location`.
///
/// If either header value contains bytes `HeaderValue` rejects, the offending
/// header is dropped rather than panicking. `location` and `cookie` are built
/// from controlled inputs (constants and a JWT we just signed), so this is
/// defense-in-depth, not an expected branch.
fn redirect_with_cookie(location: &str, cookie: &str) -> Response {
    let mut resp = Response::new(Body::empty());
    *resp.status_mut() = StatusCode::SEE_OTHER;
    if let Ok(value) = axum::http::HeaderValue::from_str(location) {
        resp.headers_mut().insert(LOCATION, value);
    }
    if let Ok(value) = axum::http::HeaderValue::from_str(cookie) {
        resp.headers_mut().insert(SET_COOKIE, value);
    }
    resp
}

// -- Helpers ----------------------------------------------------------------

/// Extract a named cookie value from a `Cookie` header string.
fn extract_cookie<'a>(cookies: &'a str, name: &str) -> Option<&'a str> {
    for pair in cookies.split(';') {
        let pair = pair.trim();
        if let Some(value) = pair.strip_prefix(name) {
            let value = value.trim_start();
            if let Some(value) = value.strip_prefix('=') {
                return Some(value.trim());
            }
        }
    }
    None
}

fn parse_host_from_url(value: &str) -> Option<String> {
    let value = value.trim();
    let value = value
        .strip_prefix("http://")
        .or_else(|| value.strip_prefix("https://"))?;
    let host = value.split('/').next()?.trim();
    if host.is_empty() {
        None
    } else {
        Some(host.to_string())
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use std::sync::Arc;

    use axum::Extension;
    use axum::Router;
    use axum::routing::get;
    use tower::ServiceExt;

    use assistant_auth::api_keys::InMemoryApiKeyStore;
    use assistant_auth::jwt::{JwtKeyPair, JwtManager};
    use assistant_auth::oauth2::server::InMemoryRefreshTokenStore;
    use assistant_core::identity::{Action, OrgId, ResourceKind, Role, Scope, SpaceId, UserId};
    use assistant_core::store::{
        InMemoryMembershipStore, InMemoryUserStore, MembershipStore, SpaceMembership, User,
        UserStore,
    };

    use super::*;

    /// Build a [`WebAuthConfig`] backed by in-memory stores with a shared
    /// JWT secret so we can sign tokens in tests. `alice` exists in `acme` and
    /// is a member of `eng`.
    async fn test_config() -> (WebAuthConfig, Arc<JwtManager>) {
        let (config, jwt_sign, _memberships) = test_config_with_memberships().await;
        (config, jwt_sign)
    }

    /// Like [`test_config`], also returning the membership store so a test can
    /// change what `alice` holds after her token was signed.
    async fn test_config_with_memberships()
    -> (WebAuthConfig, Arc<JwtManager>, Arc<InMemoryMembershipStore>) {
        let secret = b"test-secret-that-is-long-enough!!";
        let kp_state = JwtKeyPair::from_secret(secret).unwrap();
        let kp_sign = JwtKeyPair::from_secret(secret).unwrap();

        let jwt_state = Arc::new(JwtManager::new(
            kp_state,
            "https://test.local".into(),
            "https://test.local".into(),
        ));
        let jwt_sign = Arc::new(JwtManager::new(
            kp_sign,
            "https://test.local".into(),
            "https://test.local".into(),
        ));

        let users = Arc::new(InMemoryUserStore::default());
        let memberships = Arc::new(InMemoryMembershipStore::default());
        let now = chrono::Utc::now();
        users
            .create_user(&User {
                id: UserId::from("alice"),
                org_id: OrgId::from("acme"),
                email: "alice@acme.com".into(),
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
                space_id: SpaceId::from("eng"),
                role: Role::Member,
                created_at: now,
            })
            .await
            .unwrap();

        let config = WebAuthConfig {
            auth_state: AuthState {
                jwt_manager: jwt_state,
                api_key_store: Arc::new(InMemoryApiKeyStore::new()),
                users,
                memberships: memberships.clone(),
                refresh_tokens: Arc::new(InMemoryRefreshTokenStore::default()),
                legacy_token: Some("legacy-token-123".into()),
                legacy_context: Some(make_admin_context()),
            },
            secure_cookie: false,
        };

        (config, jwt_sign, memberships)
    }

    fn make_admin_context() -> AuthContext {
        let mut space_roles = HashMap::new();
        space_roles.insert(SpaceId::from("default"), Role::OrgAdmin);
        AuthContext {
            user_id: UserId::from("admin"),
            org_id: OrgId::from("default"),
            email: "admin@local".into(),
            space_roles,
            scopes: vec![Scope::new(
                assistant_core::identity::ResourceKind::Org,
                assistant_core::identity::Action::Manage,
            )],
            client_id: "legacy".into(),
        }
    }

    fn make_user_context() -> AuthContext {
        let mut space_roles = HashMap::new();
        space_roles.insert(SpaceId::from("eng"), Role::Member);
        AuthContext {
            user_id: UserId::from("alice"),
            org_id: OrgId::from("acme"),
            email: "alice@acme.com".into(),
            space_roles,
            scopes: vec![
                Scope::new(ResourceKind::Conversations, Action::Read),
                Scope::new(ResourceKind::Conversations, Action::Write),
                Scope::new(ResourceKind::Personas, Action::Read),
            ],
            client_id: "webui".into(),
        }
    }

    /// Build a test app that returns the extracted AuthContext user_id.
    fn test_app(config: WebAuthConfig) -> Router {
        async fn whoami(Extension(ctx): Extension<AuthContext>) -> String {
            ctx.user_id.to_string()
        }

        Router::new()
            .route("/whoami", get(whoami))
            .route_layer(axum::middleware::from_fn_with_state(config, require_auth))
    }

    // -- Tests: revocation and live roles -------------------------------------

    async fn status_of(app: Router, header: (&str, String)) -> StatusCode {
        app.oneshot(
            axum::http::Request::builder()
                .uri("/whoami")
                .header(header.0, header.1)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap()
        .status()
    }

    fn bearer(token: &str) -> (&'static str, String) {
        ("authorization", format!("Bearer {token}"))
    }

    fn session(token: &str) -> (&'static str, String) {
        ("cookie", format!("{SESSION_COOKIE}={token}"))
    }

    #[tokio::test]
    async fn bearer_jwt_is_rejected_after_token_version_bump() {
        let (config, jwt_sign) = test_config().await;
        let token = jwt_sign
            .sign(&make_user_context(), "acme", "Alice", 0)
            .unwrap();
        let users = config.auth_state.users.clone();
        let app = test_app(config);
        assert_eq!(status_of(app.clone(), bearer(&token)).await, StatusCode::OK);

        users
            .bump_token_version(&UserId::from("alice"))
            .await
            .unwrap();

        assert_eq!(
            status_of(app, bearer(&token)).await,
            StatusCode::UNAUTHORIZED
        );
    }

    #[tokio::test]
    async fn session_cookie_is_rejected_after_token_version_bump() {
        let (config, jwt_sign) = test_config().await;
        let token = jwt_sign
            .sign(&make_user_context(), "acme", "Alice", 0)
            .unwrap();
        let users = config.auth_state.users.clone();
        let app = test_app(config);
        assert_eq!(
            status_of(app.clone(), session(&token)).await,
            StatusCode::OK
        );

        users
            .bump_token_version(&UserId::from("alice"))
            .await
            .unwrap();

        assert_eq!(
            status_of(app, session(&token)).await,
            StatusCode::UNAUTHORIZED
        );
    }

    #[tokio::test]
    async fn jwt_of_a_deleted_user_is_rejected() {
        let (config, jwt_sign) = test_config().await;
        let token = jwt_sign
            .sign(&make_user_context(), "acme", "Alice", 0)
            .unwrap();
        config
            .auth_state
            .users
            .delete_user(&UserId::from("alice"))
            .await
            .unwrap();

        assert_eq!(
            status_of(test_app(config), bearer(&token)).await,
            StatusCode::UNAUTHORIZED
        );
    }

    #[tokio::test]
    async fn removed_member_loses_the_space_on_the_next_request() {
        async fn eng_role(Extension(ctx): Extension<AuthContext>) -> String {
            ctx.role_in(&SpaceId::from("eng"))
                .map(|r| r.to_string())
                .unwrap_or_else(|| "none".into())
        }
        let (config, jwt_sign, memberships) = test_config_with_memberships().await;
        let token = jwt_sign
            .sign(&make_user_context(), "acme", "Alice", 0)
            .unwrap();
        let app = Router::new()
            .route("/eng", get(eng_role))
            .route_layer(axum::middleware::from_fn_with_state(config, require_auth));
        let call = |app: Router| {
            let token = token.clone();
            async move {
                let resp = app
                    .oneshot(
                        axum::http::Request::builder()
                            .uri("/eng")
                            .header("authorization", format!("Bearer {token}"))
                            .body(Body::empty())
                            .unwrap(),
                    )
                    .await
                    .unwrap();
                let body = axum::body::to_bytes(resp.into_body(), usize::MAX)
                    .await
                    .unwrap();
                String::from_utf8(body.to_vec()).unwrap()
            }
        };

        assert_eq!(call(app.clone()).await, "member");

        memberships
            .remove_membership(&UserId::from("alice"), &SpaceId::from("eng"))
            .await
            .unwrap();

        assert_eq!(call(app).await, "none");
    }

    // -- Tests: Bearer JWT ---------------------------------------------------

    #[tokio::test]
    async fn bearer_jwt_produces_auth_context() {
        let (config, jwt_sign) = test_config().await;
        let app = test_app(config);

        let ctx = make_user_context();
        let token = jwt_sign.sign(&ctx, "acme", "Alice", 0).unwrap();

        let resp = app
            .oneshot(
                axum::http::Request::builder()
                    .uri("/whoami")
                    .header("authorization", format!("Bearer {token}"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();

        assert_eq!(resp.status(), StatusCode::OK, "valid JWT should pass auth");
        let body = axum::body::to_bytes(resp.into_body(), usize::MAX)
            .await
            .unwrap();
        assert_eq!(
            String::from_utf8_lossy(&body),
            "alice",
            "AuthContext should contain the JWT user_id"
        );
    }

    // -- Tests: query-string token --------------------------------------------

    /// Mounts the routes under `/api` like the real router does.
    fn stream_app(config: WebAuthConfig) -> Router {
        async fn whoami(Extension(ctx): Extension<AuthContext>) -> String {
            ctx.user_id.to_string()
        }

        Router::new()
            .nest(
                "/api",
                Router::new()
                    .route("/conversations/stream", get(whoami).post(whoami))
                    .route("/conversations", get(whoami)),
            )
            .route_layer(axum::middleware::from_fn_with_state(config, require_auth))
    }

    async fn send(
        app: Router,
        method: Method,
        uri: &str,
        header: Option<(&str, String)>,
    ) -> (StatusCode, String) {
        let mut request = axum::http::Request::builder().method(method).uri(uri);
        if let Some((name, value)) = header {
            request = request.header(name, value);
        }
        let resp = app
            .oneshot(request.body(Body::empty()).unwrap())
            .await
            .unwrap();
        let status = resp.status();
        let body = axum::body::to_bytes(resp.into_body(), usize::MAX)
            .await
            .unwrap();
        (status, String::from_utf8_lossy(&body).into_owned())
    }

    #[tokio::test]
    async fn conversation_stream_accepts_query_token() {
        let (config, jwt_sign) = test_config().await;
        let jwt = jwt_sign
            .sign(&make_user_context(), "acme", "Alice", 0)
            .unwrap();
        let app = stream_app(config);

        for (token, user) in [(jwt.as_str(), "alice"), ("legacy%2Dtoken%2D123", "admin")] {
            let uri = format!("/api/conversations/stream?space_id=s1&access_token={token}");
            assert_eq!(
                send(app.clone(), Method::GET, &uri, None).await,
                (StatusCode::OK, user.to_owned()),
                "EventSource can only send its token in the URL"
            );
        }
    }

    #[tokio::test]
    async fn conversation_stream_rejects_invalid_query_token() {
        let (config, _) = test_config().await;
        let uri = "/api/conversations/stream?access_token=garbage";
        assert_eq!(
            send(stream_app(config), Method::GET, uri, None).await.0,
            StatusCode::UNAUTHORIZED
        );
    }

    #[tokio::test]
    async fn query_token_is_ignored_outside_the_conversation_stream() {
        let (config, _) = test_config().await;
        let app = stream_app(config);
        for (method, path) in [
            (Method::GET, "/api/conversations"),
            (Method::POST, "/api/conversations/stream"),
        ] {
            let uri = format!("{path}?access_token=legacy-token-123");
            assert_eq!(
                send(app.clone(), method.clone(), &uri, None).await.0,
                StatusCode::UNAUTHORIZED,
                "{method} {path} must not take a token from the URL"
            );
        }
    }

    #[tokio::test]
    async fn authorization_header_wins_over_query_token() {
        let (config, jwt_sign) = test_config().await;
        let jwt = jwt_sign
            .sign(&make_user_context(), "acme", "Alice", 0)
            .unwrap();
        let uri = "/api/conversations/stream?access_token=legacy-token-123";
        assert_eq!(
            send(stream_app(config), Method::GET, uri, Some(bearer(&jwt))).await,
            (StatusCode::OK, "alice".to_owned())
        );
    }

    // -- Tests: Legacy token -------------------------------------------------

    #[tokio::test]
    async fn bearer_legacy_token_produces_admin_context() {
        let (config, _jwt_sign) = test_config().await;
        let app = test_app(config);

        let resp = app
            .oneshot(
                axum::http::Request::builder()
                    .uri("/whoami")
                    .header("authorization", "Bearer legacy-token-123")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();

        assert_eq!(
            resp.status(),
            StatusCode::OK,
            "legacy token should pass auth"
        );
        let body = axum::body::to_bytes(resp.into_body(), usize::MAX)
            .await
            .unwrap();
        assert_eq!(
            String::from_utf8_lossy(&body),
            "admin",
            "legacy token should map to admin context"
        );
    }

    // -- Tests: API key ------------------------------------------------------

    #[tokio::test]
    async fn bearer_api_key_produces_auth_context() {
        let (config, _jwt_sign) = test_config().await;

        // Store an API key in the in-memory store.
        let key = assistant_auth::api_keys::generate_key();
        let mut space_roles = HashMap::new();
        space_roles.insert(SpaceId::from("eng"), Role::Member);
        let record = assistant_core::auth::ApiKeyRecord {
            id: "key_test".into(),
            user_id: UserId::from("alice"),
            name: "Test Key".into(),
            key_hash: key.key_hash.clone(),
            key_prefix: key.key_prefix.clone(),
            org_id: OrgId::from("acme"),
            space_roles,
            scopes: vec![],
            expires_at: None,
            created_at: chrono::Utc::now(),
        };
        config
            .auth_state
            .api_key_store
            .store_key(record)
            .await
            .unwrap();

        let app = test_app(config);

        let resp = app
            .oneshot(
                axum::http::Request::builder()
                    .uri("/whoami")
                    .header("authorization", format!("Bearer {}", key.plaintext))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();

        assert_eq!(
            resp.status(),
            StatusCode::OK,
            "valid API key should pass auth"
        );
        let body = axum::body::to_bytes(resp.into_body(), usize::MAX)
            .await
            .unwrap();
        assert_eq!(
            String::from_utf8_lossy(&body),
            "alice",
            "API key should resolve to the key owner"
        );
    }

    // -- Tests: Session cookie -----------------------------------------------

    #[tokio::test]
    async fn session_cookie_jwt_produces_auth_context() {
        let (config, jwt_sign) = test_config().await;
        let app = test_app(config);

        let ctx = make_user_context();
        let jwt = jwt_sign.sign(&ctx, "acme", "Alice", 0).unwrap();

        let resp = app
            .oneshot(
                axum::http::Request::builder()
                    .uri("/whoami")
                    .header("cookie", format!("{}={}", SESSION_COOKIE, jwt))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();

        assert_eq!(
            resp.status(),
            StatusCode::OK,
            "valid session cookie JWT should pass auth"
        );
        let body = axum::body::to_bytes(resp.into_body(), usize::MAX)
            .await
            .unwrap();
        assert_eq!(
            String::from_utf8_lossy(&body),
            "alice",
            "session cookie should resolve to JWT user"
        );
    }

    // -- Tests: Unauthenticated requests ------------------------------------

    #[tokio::test]
    async fn missing_auth_returns_401_for_api() {
        let (config, _jwt_sign) = test_config().await;
        let app = test_app(config);

        let resp = app
            .oneshot(
                axum::http::Request::builder()
                    .uri("/whoami")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();

        assert_eq!(
            resp.status(),
            StatusCode::UNAUTHORIZED,
            "missing auth should return 401 for API requests"
        );
    }

    #[tokio::test]
    async fn missing_auth_redirects_browsers() {
        let (config, _jwt_sign) = test_config().await;
        let app = test_app(config);

        let resp = app
            .oneshot(
                axum::http::Request::builder()
                    .uri("/whoami")
                    .header("accept", "text/html")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();

        assert_eq!(
            resp.status(),
            StatusCode::SEE_OTHER,
            "missing auth should redirect browsers"
        );
        assert_eq!(
            resp.headers().get("location").unwrap().to_str().unwrap(),
            "/login"
        );
    }

    #[tokio::test]
    async fn invalid_bearer_returns_401() {
        let (config, _jwt_sign) = test_config().await;
        let app = test_app(config);

        let resp = app
            .oneshot(
                axum::http::Request::builder()
                    .uri("/whoami")
                    .header("authorization", "Bearer invalid-garbage")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();

        assert_eq!(
            resp.status(),
            StatusCode::UNAUTHORIZED,
            "invalid bearer should return 401"
        );
    }

    #[tokio::test]
    async fn invalid_session_cookie_returns_401() {
        let (config, _jwt_sign) = test_config().await;
        let app = test_app(config);

        // Sign a JWT with a different secret so it fails signature validation.
        let other_kp = JwtKeyPair::from_secret(b"other-secret-that-is-long-enough").unwrap();
        let other_mgr = JwtManager::new(
            other_kp,
            "https://test.local".into(),
            "https://test.local".into(),
        );
        let ctx = make_user_context();
        let bad_jwt = other_mgr.sign(&ctx, "acme", "Alice", 0).unwrap();

        let resp = app
            .oneshot(
                axum::http::Request::builder()
                    .uri("/whoami")
                    .header("cookie", format!("{}={}", SESSION_COOKIE, bad_jwt))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();

        assert_eq!(
            resp.status(),
            StatusCode::UNAUTHORIZED,
            "session cookie signed with wrong secret should return 401"
        );
    }

    #[tokio::test]
    async fn expired_session_cookie_returns_401() {
        // Build a JwtManager with a negative TTL so the token is already expired.
        let kp = JwtKeyPair::from_secret(b"test-secret-key-for-unit-tests!").unwrap();
        let expired_mgr =
            JwtManager::new(kp, "https://test.local".into(), "https://test.local".into())
                .with_access_ttl(chrono::Duration::seconds(-120));

        let ctx = make_user_context();
        let expired_jwt = expired_mgr.sign(&ctx, "acme", "Alice", 0).unwrap();

        // The auth config uses the same secret so signature is valid, but the
        // token is expired.
        let verify_kp = JwtKeyPair::from_secret(b"test-secret-key-for-unit-tests!").unwrap();
        let verify_mgr = Arc::new(JwtManager::new(
            verify_kp,
            "https://test.local".into(),
            "https://test.local".into(),
        ));
        let config = WebAuthConfig {
            auth_state: AuthState {
                jwt_manager: verify_mgr,
                api_key_store: Arc::new(InMemoryApiKeyStore::new()),
                users: Arc::new(InMemoryUserStore::default()),
                memberships: Arc::new(InMemoryMembershipStore::default()),
                refresh_tokens: Arc::new(InMemoryRefreshTokenStore::default()),
                legacy_token: None,
                legacy_context: None,
            },
            secure_cookie: false,
        };
        let app = test_app(config);

        let resp = app
            .oneshot(
                axum::http::Request::builder()
                    .uri("/whoami")
                    .header("cookie", format!("{}={}", SESSION_COOKIE, expired_jwt))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();

        assert_eq!(
            resp.status(),
            StatusCode::UNAUTHORIZED,
            "expired session cookie should return 401"
        );
    }

    // -- Tests: CSRF (require_same_origin_mutation) ---------------------------

    use axum::routing::post;

    /// Build a test app with CSRF middleware on a POST endpoint.
    fn csrf_app() -> Router {
        async fn ok() -> &'static str {
            "ok"
        }

        Router::new()
            .route("/action", post(ok))
            .route("/action", get(ok))
            .route_layer(axum::middleware::from_fn(require_same_origin_mutation))
    }

    #[tokio::test]
    async fn csrf_allows_safe_methods() {
        let app = csrf_app();
        let resp = app
            .oneshot(
                axum::http::Request::builder()
                    .method("GET")
                    .uri("/action")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(
            resp.status(),
            StatusCode::OK,
            "GET should bypass CSRF check"
        );
    }

    /// CSRF middleware behind `require_auth`, as wired in `lib.rs`.
    fn csrf_app_with_auth(config: WebAuthConfig) -> Router {
        async fn ok() -> &'static str {
            "ok"
        }

        Router::new()
            .route("/action", post(ok))
            .route_layer(axum::middleware::from_fn(require_same_origin_mutation))
            .route_layer(axum::middleware::from_fn_with_state(config, require_auth))
    }

    fn post_action(headers: &[(&str, String)]) -> axum::http::Request<Body> {
        let mut builder = axum::http::Request::builder()
            .method("POST")
            .uri("/action")
            .header("host", "example.com");
        for (name, value) in headers {
            builder = builder.header(*name, value);
        }
        builder.body(Body::empty()).unwrap()
    }

    #[tokio::test]
    async fn csrf_allows_validated_bearer_without_origin() {
        let (config, jwt_sign) = test_config().await;
        let token = jwt_sign
            .sign(&make_user_context(), "acme", "Alice", 0)
            .unwrap();
        let resp = csrf_app_with_auth(config)
            .oneshot(post_action(&[("authorization", format!("Bearer {token}"))]))
            .await
            .unwrap();
        assert_eq!(
            resp.status(),
            StatusCode::OK,
            "validated Bearer POST should bypass the origin check"
        );
    }

    #[tokio::test]
    async fn csrf_rejects_unvalidated_bearer_prefix() {
        let app = csrf_app();
        let resp = app
            .oneshot(post_action(&[(
                "authorization",
                "Bearer some-token".into(),
            )]))
            .await
            .unwrap();
        assert_eq!(
            resp.status(),
            StatusCode::FORBIDDEN,
            "a Bearer prefix alone must not bypass the origin check"
        );
    }

    #[tokio::test]
    async fn csrf_rejects_cookie_session_with_bogus_bearer_header() {
        let (config, jwt_sign) = test_config().await;
        let jwt = jwt_sign
            .sign(&make_user_context(), "acme", "Alice", 0)
            .unwrap();
        let resp = csrf_app_with_auth(config)
            .oneshot(post_action(&[
                ("authorization", "Bearer bogus".into()),
                ("cookie", format!("{SESSION_COOKIE}={jwt}")),
            ]))
            .await
            .unwrap();
        assert_eq!(
            resp.status(),
            StatusCode::FORBIDDEN,
            "cookie-authenticated POST with an invalid Bearer header must still be origin-checked"
        );
    }

    // -- Tests: CSRF on /login and /logout -----------------------------------

    async fn session_app() -> Router {
        let (config, _jwt_sign) = test_config().await;
        session_router().with_state(config)
    }

    #[tokio::test]
    async fn refreshing_login_serves_flutter() {
        let response = session_app()
            .await
            .oneshot(
                axum::http::Request::get("/login")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        let body = axum::body::to_bytes(response.into_body(), usize::MAX)
            .await
            .unwrap();
        let index = crate::flutter_assets::flutter_handler("/".parse().unwrap())
            .await
            .into_response();
        let expected = axum::body::to_bytes(index.into_body(), usize::MAX)
            .await
            .unwrap();
        assert!(body == expected, "refresh should load the Flutter app");
    }

    fn session_post(uri: &str, origin: Option<&str>) -> axum::http::Request<Body> {
        let mut builder = axum::http::Request::builder()
            .method("POST")
            .uri(uri)
            .header("host", "example.com")
            .header("content-type", "application/x-www-form-urlencoded");
        if let Some(origin) = origin {
            builder = builder.header("origin", origin);
        }
        builder.body(Body::from("token=wrong")).unwrap()
    }

    #[tokio::test]
    async fn login_post_without_origin_is_forbidden() {
        let resp = session_app()
            .await
            .oneshot(session_post("/login", None))
            .await
            .unwrap();
        assert_eq!(resp.status(), StatusCode::FORBIDDEN);
    }

    #[tokio::test]
    async fn login_post_from_foreign_origin_is_forbidden() {
        let resp = session_app()
            .await
            .oneshot(session_post("/login", Some("https://evil.com")))
            .await
            .unwrap();
        assert_eq!(resp.status(), StatusCode::FORBIDDEN);
    }

    #[tokio::test]
    async fn login_post_from_same_origin_is_processed() {
        let resp = session_app()
            .await
            .oneshot(session_post("/login", Some("https://example.com")))
            .await
            .unwrap();
        assert_eq!(
            resp.status(),
            StatusCode::OK,
            "same-origin login reaches the handler (wrong token re-renders the form)"
        );
    }

    #[tokio::test]
    async fn logout_voids_the_session_cookie_jwt() {
        let (config, jwt_sign) = test_config().await;
        let token = jwt_sign
            .sign(&make_user_context(), "acme", "Alice", 0)
            .unwrap();
        let users = config.auth_state.users.clone();
        let auth_state = config.auth_state.clone();
        let request = axum::http::Request::builder()
            .method("POST")
            .uri("/logout")
            .header("host", "example.com")
            .header("origin", "https://example.com")
            .header("cookie", format!("{SESSION_COOKIE}={token}"))
            .body(Body::empty())
            .unwrap();

        let resp = session_router()
            .with_state(config)
            .oneshot(request)
            .await
            .unwrap();

        assert_eq!(resp.status(), StatusCode::SEE_OTHER);
        let state = users.session_state(&UserId::from("alice")).await.unwrap();
        assert_eq!(state.unwrap().token_version, 1);
        assert!(
            matches!(
                auth_state.authenticate_jwt(&token).await,
                Err(SessionError::Rejected)
            ),
            "the cookie JWT must be dead after logout"
        );
    }

    #[tokio::test]
    async fn logout_with_a_bogus_cookie_revokes_nothing() {
        let (config, _jwt_sign) = test_config().await;
        let users = config.auth_state.users.clone();
        let request = axum::http::Request::builder()
            .method("POST")
            .uri("/logout")
            .header("host", "example.com")
            .header("origin", "https://example.com")
            .header("cookie", format!("{SESSION_COOKIE}=not-a-jwt"))
            .body(Body::empty())
            .unwrap();

        let resp = session_router()
            .with_state(config)
            .oneshot(request)
            .await
            .unwrap();

        assert_eq!(resp.status(), StatusCode::SEE_OTHER);
        let state = users.session_state(&UserId::from("alice")).await.unwrap();
        assert_eq!(state.unwrap().token_version, 0);
    }

    #[tokio::test]
    async fn logout_requires_same_origin() {
        let forbidden = session_app()
            .await
            .oneshot(session_post("/logout", Some("https://evil.com")))
            .await
            .unwrap();
        assert_eq!(forbidden.status(), StatusCode::FORBIDDEN);

        let ok = session_app()
            .await
            .oneshot(session_post("/logout", Some("https://example.com")))
            .await
            .unwrap();
        assert_eq!(ok.status(), StatusCode::SEE_OTHER);
    }

    #[tokio::test]
    async fn login_page_get_needs_no_origin() {
        let resp = session_app()
            .await
            .oneshot(
                axum::http::Request::builder()
                    .uri("/login")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(resp.status(), StatusCode::OK);
    }

    #[tokio::test]
    async fn csrf_allows_matching_origin() {
        let app = csrf_app();
        let resp = app
            .oneshot(
                axum::http::Request::builder()
                    .method("POST")
                    .uri("/action")
                    .header("host", "example.com")
                    .header("origin", "https://example.com")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(
            resp.status(),
            StatusCode::OK,
            "POST with matching Origin should pass"
        );
    }

    #[tokio::test]
    async fn csrf_blocks_mismatched_origin() {
        let app = csrf_app();
        let resp = app
            .oneshot(
                axum::http::Request::builder()
                    .method("POST")
                    .uri("/action")
                    .header("host", "example.com")
                    .header("origin", "https://evil.com")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(
            resp.status(),
            StatusCode::FORBIDDEN,
            "POST with mismatched Origin should be blocked"
        );
    }

    #[tokio::test]
    async fn csrf_allows_mixed_case_origin() {
        let app = csrf_app();
        let resp = app
            .oneshot(
                axum::http::Request::builder()
                    .method("POST")
                    .uri("/action")
                    .header("host", "Example.COM")
                    .header("origin", "https://example.com")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(
            resp.status(),
            StatusCode::OK,
            "POST with case-different but matching Origin should pass"
        );
    }

    #[tokio::test]
    async fn csrf_blocks_missing_origin_on_mutation() {
        let app = csrf_app();
        let resp = app
            .oneshot(
                axum::http::Request::builder()
                    .method("POST")
                    .uri("/action")
                    .header("host", "example.com")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(
            resp.status(),
            StatusCode::FORBIDDEN,
            "POST without Origin/Referer should be blocked"
        );
    }

    #[tokio::test]
    async fn csrf_falls_back_to_referer() {
        let app = csrf_app();
        let resp = app
            .oneshot(
                axum::http::Request::builder()
                    .method("POST")
                    .uri("/action")
                    .header("host", "example.com")
                    .header("referer", "https://example.com/page")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(
            resp.status(),
            StatusCode::OK,
            "POST with matching Referer (no Origin) should pass"
        );
    }

    // -- Tests: Helpers (kept from original) ----------------------------------

    #[test]
    fn test_extract_cookie() {
        let cookies = "foo=bar; assistant_session=abc123; other=val";
        assert_eq!(extract_cookie(cookies, "assistant_session"), Some("abc123"));
        assert_eq!(extract_cookie(cookies, "foo"), Some("bar"));
        assert_eq!(extract_cookie(cookies, "missing"), None);
    }

    #[test]
    fn test_extract_cookie_single() {
        assert_eq!(
            extract_cookie("assistant_session=xyz", "assistant_session"),
            Some("xyz")
        );
    }

    // ── login_html ──────────────────────────────────────────────────────

    #[test]
    fn login_html_without_error_omits_error_div() {
        let Html(body) = login_html(None);
        assert!(body.contains("<form method=\"POST\" action=\"/login\""));
        // The class is declared in the CSS style block regardless; we only
        // care that there's no error <div role="alert">.
        assert!(!body.contains(r#"role="alert""#));
        assert!(!body.contains("id=\"login-error\""));
    }

    #[test]
    fn login_html_with_error_renders_alert_block() {
        let Html(body) = login_html(Some("Invalid token."));
        assert!(body.contains("login-error"));
        assert!(body.contains("Invalid token."));
        assert!(body.contains(r#"role="alert""#));
    }

    // ── parse_host_from_url ─────────────────────────────────────────────

    #[test]
    fn parse_host_from_url_strips_scheme_and_path() {
        assert_eq!(
            parse_host_from_url("https://example.com/path"),
            Some("example.com".to_string())
        );
        assert_eq!(
            parse_host_from_url("http://localhost:8080/api"),
            Some("localhost:8080".to_string())
        );
    }

    #[test]
    fn parse_host_from_url_returns_none_for_missing_scheme() {
        assert!(parse_host_from_url("example.com").is_none());
        assert!(parse_host_from_url("ftp://example.com").is_none());
        assert!(parse_host_from_url("").is_none());
    }

    #[test]
    fn parse_host_from_url_returns_none_for_scheme_only() {
        assert!(parse_host_from_url("https://").is_none());
        assert!(parse_host_from_url("http://").is_none());
    }

    #[test]
    fn parse_host_from_url_trims_whitespace_around_input() {
        assert_eq!(
            parse_host_from_url("  https://example.com  "),
            Some("example.com".to_string())
        );
    }

    // ── extract_cookie — edge cases ────────────────────────────────────

    #[test]
    fn extract_cookie_handles_leading_whitespace_in_each_pair() {
        let cookies = " foo=bar;  baz=qux  ; assistant_session=xyz";
        assert_eq!(extract_cookie(cookies, "assistant_session"), Some("xyz"));
        assert_eq!(extract_cookie(cookies, "baz"), Some("qux"));
        assert_eq!(extract_cookie(cookies, "foo"), Some("bar"));
    }

    #[test]
    fn extract_cookie_returns_none_for_empty_cookie_header() {
        assert!(extract_cookie("", "assistant_session").is_none());
    }

    #[test]
    fn extract_cookie_does_not_match_prefix_of_another_name() {
        // Without the `=` check the function might match `foo_session` for
        // a query of `foo`. Regression test for the strip_prefix logic.
        let cookies = "foo_session=xyz; other=val";
        // Asserting the actual behavior: `foo_session` does NOT match `foo`
        // because after `strip_prefix("foo")` we get `_session=xyz`, which
        // starts with `_`, not `=` — so the function returns None for `foo`.
        assert!(extract_cookie(cookies, "foo").is_none());
    }
}
