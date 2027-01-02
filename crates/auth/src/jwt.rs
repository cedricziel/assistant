//! JWT signing and validation.
//!
//! Uses HS256 (HMAC-SHA256) with a 256-bit shared secret for single-server
//! deployments. Keys can be generated fresh or loaded from secret files.

use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;

use anyhow::{Context, Result};
use chrono::Duration;
use jsonwebtoken::{
    Algorithm, DecodingKey, EncodingKey, Header, TokenData, Validation, decode, encode,
};
use serde::{Deserialize, Serialize};

use assistant_core::auth::AuthContext;
use assistant_core::clock::{Clock, SystemClock};
use assistant_core::identity::{OrgId, Role, SpaceId, UserId};

// -- Claims --

/// JWT claims issued by the assistant server.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Claims {
    /// Issuer (the assistant server URL).
    pub iss: String,
    /// Subject (user ID).
    pub sub: String,
    /// Audience.
    pub aud: String,
    /// Expiration (unix timestamp).
    pub exp: i64,
    /// Issued at (unix timestamp).
    pub iat: i64,
    /// Unique token ID.
    pub jti: String,
    /// The user's session generation when the token was signed. A token is
    /// only honoured while it equals the user's current `token_version`.
    pub tv: u64,

    /// Organization ID.
    pub org_id: String,
    /// Organization slug.
    pub org_slug: String,
    /// User email.
    pub email: String,
    /// User display name.
    pub name: String,
    /// OAuth2 client ID that requested this token.
    pub client_id: String,
    /// Space-separated scope string (standard OAuth2 format).
    #[serde(default)]
    pub scope: String,
    /// Optional per-scope resource ID restrictions (e.g. from API keys).
    /// Key = scope string ("personas:read"), value = allowed resource IDs.
    #[serde(default, skip_serializing_if = "HashMap::is_empty")]
    pub scope_restrictions: HashMap<String, Vec<String>>,
    /// The most a token made from an API key may hold in each space: the
    /// key's roles. Absent on every other token. It only narrows: the roles
    /// themselves still come from `org.db`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub role_cap: Option<HashMap<SpaceId, Role>>,
}

// -- Key pair --

/// A shared secret for signing and verifying JWTs (HS256).
pub struct JwtKeyPair {
    encoding: EncodingKey,
    decoding: DecodingKey,
}

impl JwtKeyPair {
    /// Generate a new 256-bit random shared secret.
    pub fn generate() -> Result<Self> {
        let secret = generate_secret();
        Ok(Self {
            encoding: EncodingKey::from_secret(&secret)?,
            decoding: DecodingKey::from_secret(&secret)?,
        })
    }

    /// Create a key pair from a shared secret (HS256).
    pub fn from_secret(secret: &[u8]) -> Result<Self> {
        Ok(Self {
            encoding: EncodingKey::from_secret(secret)?,
            decoding: DecodingKey::from_secret(secret)?,
        })
    }

    /// Load a key pair from a secret file, or generate and persist one.
    pub fn load_or_generate(path: &Path) -> Result<Self> {
        if path.exists() {
            let secret =
                std::fs::read(path).with_context(|| format!("reading JWT secret from {path:?}"))?;
            Self::from_secret(&secret)
        } else {
            let secret = generate_secret();
            if let Some(parent) = path.parent() {
                std::fs::create_dir_all(parent)
                    .with_context(|| format!("creating directory for {path:?}"))?;
            }
            // On Unix, create file with 0600 atomically to avoid a race
            // where umask could briefly make the secret world-readable.
            #[cfg(unix)]
            {
                use std::io::Write;
                use std::os::unix::fs::OpenOptionsExt;
                let mut f = std::fs::OpenOptions::new()
                    .write(true)
                    .create_new(true)
                    .mode(0o600)
                    .open(path)
                    .with_context(|| format!("writing JWT secret to {path:?}"))?;
                f.write_all(&secret)
                    .with_context(|| format!("writing JWT secret to {path:?}"))?;
            }
            #[cfg(not(unix))]
            {
                std::fs::write(path, &secret)
                    .with_context(|| format!("writing JWT secret to {path:?}"))?;
            }
            Self::from_secret(&secret)
        }
    }
}

/// Generate a 256-bit random secret.
fn generate_secret() -> Vec<u8> {
    use rand::RngExt;
    let mut rng = rand::rng();
    let mut secret = vec![0u8; 32];
    rng.fill(&mut secret[..]);
    secret
}

// -- Signer / Validator --

/// Signs and validates JWTs for the assistant server.
pub struct JwtManager {
    key_pair: JwtKeyPair,
    issuer: String,
    audience: String,
    /// Access token lifetime.
    access_ttl: Duration,
    /// Clock used for issuance timestamps (`iat`, `exp`). Defaults to
    /// `Arc::new(SystemClock)`; tests inject a `FakeClock` via
    /// [`Self::with_clock`].
    clock: Arc<dyn Clock>,
}

impl JwtManager {
    /// Create a new JWT manager with the system clock.
    pub fn new(key_pair: JwtKeyPair, issuer: String, audience: String) -> Self {
        Self {
            key_pair,
            issuer,
            audience,
            access_ttl: Duration::hours(1),
            clock: Arc::new(SystemClock),
        }
    }

    /// Override the default access token TTL.
    pub fn with_access_ttl(mut self, ttl: Duration) -> Self {
        self.access_ttl = ttl;
        self
    }

    /// Inject a [`Clock`] implementation. Tests pass `Arc::new(FakeClock::new(...))`
    /// to assert exp/iat values against virtual time without depending on
    /// `Utc::now()` drift.
    pub fn with_clock(mut self, clock: Arc<dyn Clock>) -> Self {
        self.clock = clock;
        self
    }

    /// Return the configured access token TTL in seconds.
    pub fn access_ttl_secs(&self) -> u64 {
        self.access_ttl.num_seconds().max(0) as u64
    }

    /// Sign a JWT for the given auth context, bound to the user's current
    /// `token_version` and to the manager's own (API) audience.
    pub fn sign(
        &self,
        ctx: &AuthContext,
        org_slug: &str,
        name: &str,
        token_version: u64,
    ) -> Result<String> {
        self.sign_for_audience(ctx, org_slug, name, token_version, &self.audience)
    }

    /// Like [`Self::sign`], but the token's `aud` is `audience` (RFC 8707
    /// resource-bound tokens).
    pub fn sign_for_audience(
        &self,
        ctx: &AuthContext,
        org_slug: &str,
        name: &str,
        token_version: u64,
        audience: &str,
    ) -> Result<String> {
        let now = self.clock.now();
        let exp = now + self.access_ttl;

        let scope_str = ctx
            .scopes
            .iter()
            .map(|s| s.to_string())
            .collect::<Vec<_>>()
            .join(" ");

        // Preserve resource-ID restrictions (e.g. from API keys).
        let mut scope_restrictions = HashMap::new();
        for s in &ctx.scopes {
            if let Some(ids) = &s.resource_ids {
                scope_restrictions.insert(s.to_string(), ids.clone());
            }
        }

        let claims = Claims {
            iss: self.issuer.clone(),
            sub: ctx.user_id.0.clone(),
            aud: audience.to_owned(),
            exp: exp.timestamp(),
            iat: now.timestamp(),
            jti: uuid::Uuid::new_v4().to_string(),
            tv: token_version,
            org_id: ctx.org_id.0.clone(),
            org_slug: org_slug.to_owned(),
            email: ctx.email.clone(),
            name: name.to_owned(),
            client_id: ctx.client_id.clone(),
            scope: scope_str,
            scope_restrictions,
            role_cap: ctx.is_api_key().then(|| ctx.space_roles.clone()),
        };

        let header = Header::new(Algorithm::HS256);
        encode(&header, &claims, &self.key_pair.encoding).context("failed to sign JWT")
    }

    /// Validate a JWT issued for the manager's own (API) audience and return
    /// the claims.
    pub fn validate(&self, token: &str) -> Result<Claims> {
        self.validate_for_audience(token, &self.audience)
    }

    /// Validate a JWT that must carry `audience` as its `aud`.
    pub fn validate_for_audience(&self, token: &str, audience: &str) -> Result<Claims> {
        let mut validation = Validation::new(Algorithm::HS256);
        validation.set_issuer(&[&self.issuer]);
        validation.set_audience(&[audience]);

        let token_data: TokenData<Claims> =
            decode(token, &self.key_pair.decoding, &validation).context("JWT validation failed")?;

        Ok(token_data.claims)
    }
}

/// Convert decoded JWT claims into an [`AuthContext`].
///
/// The context has no space roles: a token does not grant any, so a demoted or
/// removed member cannot keep access through an old token. Callers load the
/// live roles from `org.db` and apply [`Claims::role_cap`].
pub fn claims_to_context(claims: &Claims) -> Result<AuthContext> {
    let scopes = if claims.scope.is_empty() {
        vec![]
    } else {
        claims
            .scope
            .split(' ')
            .map(|s| {
                let mut scope = parse_scope(s)?;
                // Restore resource-ID restrictions from the JWT if present.
                if let Some(ids) = claims.scope_restrictions.get(s) {
                    scope.resource_ids = Some(ids.clone());
                }
                Ok(scope)
            })
            .collect::<Result<Vec<_>>>()?
    };

    Ok(AuthContext {
        user_id: UserId(claims.sub.clone()),
        org_id: OrgId(claims.org_id.clone()),
        email: claims.email.clone(),
        space_roles: HashMap::new(),
        scopes,
        client_id: claims.client_id.clone(),
    })
}

/// Parse a scope string like `"personas:read"` into a [`Scope`].
fn parse_scope(s: &str) -> Result<assistant_core::identity::Scope> {
    use assistant_core::identity::Scope;

    let (res_str, act_str) = s
        .split_once(':')
        .with_context(|| format!("invalid scope format: {s}"))?;
    let resource = res_str.parse().map_err(anyhow::Error::msg)?;
    let action = act_str.parse().map_err(anyhow::Error::msg)?;

    Ok(Scope::new(resource, action))
}

#[cfg(test)]
mod tests {
    use assistant_core::identity::{Action, ResourceKind, Scope};

    use super::*;

    fn make_test_context() -> AuthContext {
        let mut space_roles = HashMap::new();
        space_roles.insert(SpaceId::from("eng"), Role::Member);
        space_roles.insert(SpaceId::from("mktg"), Role::Viewer);

        AuthContext {
            user_id: UserId::from("usr_alice"),
            org_id: OrgId::from("org_acme"),
            email: "alice@acme.com".into(),
            space_roles,
            scopes: vec![
                Scope::new(ResourceKind::Personas, Action::Read),
                Scope::new(ResourceKind::Conversations, Action::Write),
            ],
            client_id: "webui".into(),
        }
    }

    #[test]
    fn sign_embeds_token_version() {
        let kp = JwtKeyPair::generate().unwrap();
        let mgr = JwtManager::new(kp, "https://test.local".into(), "https://test.local".into());

        let token = mgr.sign(&make_test_context(), "acme", "Alice", 7).unwrap();

        assert_eq!(mgr.validate(&token).unwrap().tv, 7);
    }

    #[test]
    fn sign_and_validate_roundtrip() {
        let kp = JwtKeyPair::generate().unwrap();
        let mgr = JwtManager::new(kp, "https://test.local".into(), "https://test.local".into());

        let ctx = make_test_context();
        let token = mgr.sign(&ctx, "acme", "Alice", 0).unwrap();

        let claims = mgr.validate(&token).unwrap();
        assert_eq!(claims.sub, "usr_alice");
        assert_eq!(claims.org_id, "org_acme");
        assert_eq!(claims.email, "alice@acme.com");
        assert_eq!(claims.client_id, "webui");
        assert!(claims.scope.contains("personas:read"));
        assert!(claims.scope.contains("conversations:write"));
    }

    #[test]
    fn claims_to_context_restores_identity_but_not_roles() {
        let kp = JwtKeyPair::generate().unwrap();
        let mgr = JwtManager::new(kp, "https://test.local".into(), "https://test.local".into());

        let ctx = make_test_context();
        let token = mgr.sign(&ctx, "acme", "Alice", 0).unwrap();

        let restored = claims_to_context(&mgr.validate(&token).unwrap()).unwrap();
        assert_eq!(restored.user_id, ctx.user_id);
        assert_eq!(restored.org_id, ctx.org_id);
        assert_eq!(restored.email, ctx.email);
        assert_eq!(restored.client_id, ctx.client_id);
        assert_eq!(restored.scopes, ctx.scopes);
        assert!(
            restored.space_roles.is_empty(),
            "roles must come from org.db, not the token"
        );
    }

    #[test]
    fn expired_token_is_rejected() {
        let kp = JwtKeyPair::generate().unwrap();
        let mgr = JwtManager::new(kp, "https://test.local".into(), "https://test.local".into())
            .with_access_ttl(Duration::seconds(-120)); // Well past the 60s default leeway.

        let ctx = make_test_context();
        let token = mgr.sign(&ctx, "acme", "Alice", 0).unwrap();

        let err = mgr.validate(&token);
        assert!(
            err.is_err(),
            "expected validation to fail for expired token"
        );
        // Verify the root cause is an expiration error (in the anyhow chain).
        let debug_msg = format!("{:?}", err.unwrap_err());
        assert!(
            debug_msg.contains("ExpiredSignature") || debug_msg.contains("expired"),
            "expected expiration error in chain, got: {debug_msg}"
        );
    }

    #[test]
    fn wrong_secret_is_rejected() {
        let kp1 = JwtKeyPair::from_secret(b"secret-one-that-is-long-enough!!").unwrap();
        let kp2 = JwtKeyPair::from_secret(b"secret-two-that-is-long-enough!!").unwrap();

        let mgr1 = JwtManager::new(
            kp1,
            "https://test.local".into(),
            "https://test.local".into(),
        );
        let mgr2 = JwtManager::new(
            kp2,
            "https://test.local".into(),
            "https://test.local".into(),
        );

        let ctx = make_test_context();
        let token = mgr1.sign(&ctx, "acme", "Alice", 0).unwrap();

        let err = mgr2.validate(&token);
        assert!(err.is_err());
    }

    #[test]
    fn wrong_issuer_is_rejected() {
        let kp = JwtKeyPair::generate().unwrap();
        // Sign with issuer A.
        let secret = generate_secret();
        let kp_sign = JwtKeyPair::from_secret(&secret).unwrap();
        let kp_verify = JwtKeyPair::from_secret(&secret).unwrap();

        let mgr_sign = JwtManager::new(kp_sign, "https://a.local".into(), "https://a.local".into());
        let mgr_verify = JwtManager::new(
            kp_verify,
            "https://b.local".into(),
            "https://a.local".into(),
        );

        let ctx = make_test_context();
        let token = mgr_sign.sign(&ctx, "acme", "Alice", 0).unwrap();

        let err = mgr_verify.validate(&token);
        assert!(err.is_err());
        let _ = kp; // suppress unused warning
    }

    #[test]
    fn parse_scope_roundtrip() {
        let scope = parse_scope("personas:read").unwrap();
        assert_eq!(scope.resource, ResourceKind::Personas);
        assert_eq!(scope.action, Action::Read);

        let scope = parse_scope("org:manage").unwrap();
        assert_eq!(scope.resource, ResourceKind::Org);
        assert_eq!(scope.action, Action::Manage);
    }

    #[test]
    fn parse_scope_accepts_mcp_execute() {
        let scope = parse_scope("mcp:execute").unwrap();
        assert_eq!(scope.resource, ResourceKind::Mcp);
        assert_eq!(scope.action, Action::Execute);
    }

    const MCP_AUDIENCE: &str = "https://test.local/mcp";

    fn manager() -> JwtManager {
        JwtManager::new(
            JwtKeyPair::generate().unwrap(),
            "https://test.local".into(),
            "https://test.local".into(),
        )
    }

    #[test]
    fn token_signed_for_mcp_audience_carries_that_aud() {
        let mgr = manager();

        let token = mgr
            .sign_for_audience(&make_test_context(), "acme", "Alice", 0, MCP_AUDIENCE)
            .unwrap();

        let claims = mgr.validate_for_audience(&token, MCP_AUDIENCE).unwrap();
        assert_eq!(claims.aud, MCP_AUDIENCE);
    }

    #[test]
    fn api_validation_rejects_mcp_audience_token() {
        let mgr = manager();
        let token = mgr
            .sign_for_audience(&make_test_context(), "acme", "Alice", 0, MCP_AUDIENCE)
            .unwrap();

        assert!(
            mgr.validate(&token).is_err(),
            "an MCP-audience token must not authenticate against the API audience"
        );
    }

    #[test]
    fn mcp_validation_rejects_api_audience_token() {
        let mgr = manager();
        let token = mgr.sign(&make_test_context(), "acme", "Alice", 0).unwrap();

        assert!(
            mgr.validate_for_audience(&token, MCP_AUDIENCE).is_err(),
            "an API-audience token must not authenticate against the MCP audience"
        );
    }

    #[test]
    fn parse_scope_invalid_format() {
        assert!(parse_scope("invalid").is_err());
        assert!(parse_scope("unknown:read").is_err());
        assert!(parse_scope("personas:unknown").is_err());
    }

    #[test]
    fn load_or_generate_rejects_empty_secret_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("jwt.secret");
        std::fs::write(&path, b"").unwrap();

        assert!(JwtKeyPair::load_or_generate(&path).is_err());
    }

    #[test]
    fn load_or_generate_creates_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("jwt.secret");

        let kp1 = JwtKeyPair::load_or_generate(&path).unwrap();
        assert!(path.exists());

        // Loading again should produce the same key.
        let kp2 = JwtKeyPair::load_or_generate(&path).unwrap();

        // Verify same key by signing+validating across instances.
        let mgr1 = JwtManager::new(
            kp1,
            "https://test.local".into(),
            "https://test.local".into(),
        );
        let mgr2 = JwtManager::new(
            kp2,
            "https://test.local".into(),
            "https://test.local".into(),
        );

        let ctx = make_test_context();
        let token = mgr1.sign(&ctx, "acme", "Alice", 0).unwrap();
        let claims = mgr2.validate(&token).unwrap();
        assert_eq!(claims.sub, "usr_alice");
    }

    #[test]
    fn jwt_manager_uses_injected_clock_for_iat_and_exp() {
        use assistant_core::clock::FakeClock;
        use chrono::TimeZone;
        use std::sync::Arc;

        // Seed near "now" so the resulting token still passes jsonwebtoken
        // validation (which uses Utc::now() internally — leeway covers the
        // small drift). The exact iat/exp values are asserted against the
        // injected clock, not real wall time.
        let seed = chrono::Utc::now();
        let fake = Arc::new(FakeClock::new(seed));

        let secret = generate_secret();
        let kp = JwtKeyPair::from_secret(&secret).unwrap();
        let mgr = JwtManager::new(kp, "https://test.local".into(), "https://test.local".into())
            .with_clock(fake.clone() as Arc<dyn Clock>);

        let ctx = make_test_context();
        let token = mgr.sign(&ctx, "acme", "Alice", 0).unwrap();
        let claims = mgr.validate(&token).unwrap();

        assert_eq!(
            claims.iat,
            seed.timestamp(),
            "iat must match the injected clock seed"
        );
        assert_eq!(
            claims.exp,
            (seed + Duration::hours(1)).timestamp(),
            "exp must equal iat + access_ttl from the injected clock"
        );

        // Advance the fake clock; subsequent signs reflect the new now.
        fake.advance(std::time::Duration::from_secs(300));
        let token2 = mgr.sign(&ctx, "acme", "Alice", 0).unwrap();
        let claims2 = mgr.validate(&token2).unwrap();
        assert_eq!(
            claims2.iat,
            seed.timestamp() + 300,
            "after advance(300s), iat must shift by 300s"
        );

        // Sanity: chrono should agree the FakeClock advanced.
        let _ = chrono::Utc.timestamp_opt(claims2.iat, 0); // exercise TimeZone import
    }

    #[test]
    fn empty_secret_is_rejected() {
        assert!(
            JwtKeyPair::from_secret(b"").is_err(),
            "an empty HMAC secret must not produce a key pair"
        );
    }

    #[test]
    fn rejects_token_signed_with_different_algorithm() {
        let secret = generate_secret();
        let mgr = JwtManager::new(
            JwtKeyPair::from_secret(&secret).unwrap(),
            "https://test.local".into(),
            "https://test.local".into(),
        );
        let token = mgr.sign(&make_test_context(), "acme", "Alice", 0).unwrap();
        let claims = mgr.validate(&token).unwrap();

        let hs384 = encode(
            &Header::new(Algorithm::HS384),
            &claims,
            &EncodingKey::from_secret(&secret).unwrap(),
        )
        .unwrap();

        assert!(
            mgr.validate(&hs384).is_err(),
            "HS384 token signed with the right secret must be rejected; only HS256 is allowed"
        );
    }

    #[test]
    fn rejects_alg_none_token() {
        use base64::Engine;
        use base64::engine::general_purpose::URL_SAFE_NO_PAD;

        let mgr = JwtManager::new(
            JwtKeyPair::generate().unwrap(),
            "https://test.local".into(),
            "https://test.local".into(),
        );
        let token = mgr.sign(&make_test_context(), "acme", "Alice", 0).unwrap();
        let payload = token.split('.').nth(1).unwrap();
        let header = URL_SAFE_NO_PAD.encode(br#"{"alg":"none","typ":"JWT"}"#);

        assert!(
            mgr.validate(&format!("{header}.{payload}.")).is_err(),
            "alg:none token with empty signature must be rejected"
        );
        assert!(
            mgr.validate(&format!("{header}.{payload}")).is_err(),
            "alg:none token without signature segment must be rejected"
        );
    }
}
