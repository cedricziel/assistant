//! Org-level storage layer backed by SQLite.
//!
//! Manages the `org.db` database which holds organizations, users, spaces,
//! memberships, and auth state. Runs its own migration set separate from
//! the existing `assistant.db` migrations.

use std::path::Path;

use anyhow::{Context, Result};
use sqlx::SqlitePool;
use tracing::debug;

/// Storage layer for org-level data (org.db).
///
/// Holds the connection pool and runs org-specific migrations on creation.
#[derive(Clone)]
pub struct OrgStorageLayer {
    pool: SqlitePool,
}

impl OrgStorageLayer {
    /// Open (or create) an org database at the given path and run migrations.
    pub async fn new(db_path: &Path) -> Result<Self> {
        if let Some(parent) = db_path.parent() {
            tokio::fs::create_dir_all(parent)
                .await
                .with_context(|| format!("creating directory for org.db: {}", parent.display()))?;
        }

        let url = format!("sqlite://{}?mode=rwc", db_path.display());
        let pool = SqlitePool::connect(&url)
            .await
            .with_context(|| format!("connecting to org.db: {}", db_path.display()))?;

        run_org_migrations(&pool).await?;

        debug!(path = %db_path.display(), "org.db ready");
        Ok(Self { pool })
    }

    /// Create an in-memory org database (for tests).
    pub async fn new_in_memory() -> Result<Self> {
        let pool = SqlitePool::connect("sqlite::memory:").await?;
        run_org_migrations(&pool).await?;
        Ok(Self { pool })
    }

    /// Get the underlying pool (for building store implementations).
    pub fn pool(&self) -> &SqlitePool {
        &self.pool
    }

    /// Build a [`SqliteOrgStore`](super::org_store::SqliteOrgStore).
    pub fn org_store(&self) -> super::org_store::SqliteOrgStore {
        super::org_store::SqliteOrgStore::new(self.pool.clone())
    }

    /// Build a [`SqliteOrgOidcConfigStore`](super::org_oidc_config_store::SqliteOrgOidcConfigStore).
    pub fn oidc_config_store(&self) -> super::org_oidc_config_store::SqliteOrgOidcConfigStore {
        super::org_oidc_config_store::SqliteOrgOidcConfigStore::new(self.pool.clone())
    }

    /// Build a [`SqliteUserStore`](super::user_store::SqliteUserStore).
    pub fn user_store(&self) -> super::user_store::SqliteUserStore {
        super::user_store::SqliteUserStore::new(self.pool.clone())
    }

    /// Build a [`SqliteSpaceStore`](super::space_store::SqliteSpaceStore).
    pub fn space_store(&self) -> super::space_store::SqliteSpaceStore {
        super::space_store::SqliteSpaceStore::new(self.pool.clone())
    }

    /// Build a [`SqliteMembershipStore`](super::space_store::SqliteMembershipStore).
    pub fn membership_store(&self) -> super::space_store::SqliteMembershipStore {
        super::space_store::SqliteMembershipStore::new(self.pool.clone())
    }

    /// Build a [`SqliteApiKeyStore`](super::api_key_store::SqliteApiKeyStore).
    pub fn api_key_store(&self) -> super::api_key_store::SqliteApiKeyStore {
        super::api_key_store::SqliteApiKeyStore::new(self.pool.clone())
    }

    /// Build a [`SqliteClientStore`](super::auth_state_store::SqliteClientStore).
    pub fn client_store(&self) -> super::auth_state_store::SqliteClientStore {
        super::auth_state_store::SqliteClientStore::new(self.pool.clone())
    }

    /// Build a [`SqliteAuthCodeStore`](super::auth_state_store::SqliteAuthCodeStore).
    pub fn auth_code_store(&self) -> super::auth_state_store::SqliteAuthCodeStore {
        super::auth_state_store::SqliteAuthCodeStore::new(self.pool.clone())
    }

    /// Build a [`SqliteRefreshTokenStore`](super::auth_state_store::SqliteRefreshTokenStore).
    pub fn refresh_token_store(&self) -> super::auth_state_store::SqliteRefreshTokenStore {
        super::auth_state_store::SqliteRefreshTokenStore::new(self.pool.clone())
    }

    /// Build a [`SqliteDeviceCodeStore`](super::auth_state_store::SqliteDeviceCodeStore).
    pub fn device_code_store(&self) -> super::auth_state_store::SqliteDeviceCodeStore {
        super::auth_state_store::SqliteDeviceCodeStore::new(self.pool.clone())
    }

    /// Build a [`SqliteCatalogItemStore`](super::catalog_item_store::SqliteCatalogItemStore).
    pub fn catalog_item_store(&self) -> super::catalog_item_store::SqliteCatalogItemStore {
        super::catalog_item_store::SqliteCatalogItemStore::new(self.pool.clone())
    }

    /// Build a [`SqliteCatalogSubscriptionStore`](super::catalog_item_store::SqliteCatalogSubscriptionStore).
    pub fn catalog_subscription_store(
        &self,
    ) -> super::catalog_item_store::SqliteCatalogSubscriptionStore {
        super::catalog_item_store::SqliteCatalogSubscriptionStore::new(self.pool.clone())
    }

    /// Build a [`SqliteInterfaceInstanceStore`](super::interface_instance_store::SqliteInterfaceInstanceStore).
    pub fn interface_instance_store(
        &self,
    ) -> super::interface_instance_store::SqliteInterfaceInstanceStore {
        super::interface_instance_store::SqliteInterfaceInstanceStore::new(self.pool.clone())
    }

    /// Build a [`SqliteIntegrationStore`](super::integration_store::SqliteIntegrationStore).
    pub fn integration_store(&self) -> super::integration_store::SqliteIntegrationStore {
        super::integration_store::SqliteIntegrationStore::new(self.pool.clone())
    }

    /// Build a [`SqliteIntegrationCredentialStore`](super::integration_store::SqliteIntegrationCredentialStore).
    pub fn integration_health_store(
        &self,
    ) -> super::integration_store::SqliteIntegrationHealthStore {
        super::integration_store::SqliteIntegrationHealthStore::new(self.pool.clone())
    }

    /// Build a [`SqliteIntegrationCredentialStore`](super::integration_store::SqliteIntegrationCredentialStore).
    pub fn integration_credential_store(
        &self,
    ) -> super::integration_store::SqliteIntegrationCredentialStore {
        super::integration_store::SqliteIntegrationCredentialStore::new(self.pool.clone())
    }

    /// Build a [`SqliteIntegrationToolStore`](super::integration_store::SqliteIntegrationToolStore).
    pub fn integration_tool_store(&self) -> super::integration_store::SqliteIntegrationToolStore {
        super::integration_store::SqliteIntegrationToolStore::new(self.pool.clone())
    }

    /// Build a [`SqliteBindingStore`](super::binding_store::SqliteBindingStore).
    pub fn binding_store(&self) -> super::binding_store::SqliteBindingStore {
        super::binding_store::SqliteBindingStore::new(self.pool.clone())
    }
}

const ORG_MIGRATIONS: &[(&str, &str)] = &[
    (
        "001_org_tables",
        include_str!("../../../migrations/org/001_org_tables.sql"),
    ),
    (
        "002_auth_tables",
        include_str!("../../../migrations/org/002_auth_tables.sql"),
    ),
    (
        "003_api_keys",
        include_str!("../../../migrations/org/003_api_keys.sql"),
    ),
    (
        "004_catalog_interfaces_bindings",
        include_str!("../../../migrations/org/004_catalog_interfaces_bindings.sql"),
    ),
    (
        "006_integrations",
        include_str!("../../../migrations/org/006_integrations.sql"),
    ),
    (
        "007_user_token_version",
        include_str!("../../../migrations/org/007_user_token_version.sql"),
    ),
    (
        "008_integration_health",
        include_str!("../../../migrations/org/008_integration_health.sql"),
    ),
    (
        "009_org_oidc_configs",
        include_str!("../../../migrations/org/009_org_oidc_configs.sql"),
    ),
    (
        "010_oauth_resource_indicators",
        include_str!("../../../migrations/org/010_oauth_resource_indicators.sql"),
    ),
    (
        "011_integration_tool_policies",
        include_str!("../../../migrations/org/011_integration_tool_policies.sql"),
    ),
    (
        "012_api_key_columns",
        include_str!("../../../migrations/org/012_api_key_columns.sql"),
    ),
];

/// The migrations of [`ORG_MIGRATIONS`] that only apply to some databases.
const ORG_PRECONDITIONS: &[(&str, &str)] = &[(
    "012_api_key_columns",
    "SELECT COUNT(*) FROM pragma_table_info('api_keys') WHERE name = 'space_roles_json'",
)];

/// Run all org.db migrations in order.
async fn run_org_migrations(pool: &SqlitePool) -> Result<()> {
    crate::migrate::enable_wal(pool).await?;
    sqlx::query("PRAGMA foreign_keys=ON;").execute(pool).await?;

    crate::migrate::apply_migrations(pool, ORG_MIGRATIONS, ORG_PRECONDITIONS).await
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use assistant_core::auth::{ApiKeyRecord, ApiKeyStore as _};
    use assistant_core::identity::{Action, OrgId, ResourceKind, Role, Scope, SpaceId, UserId};

    use super::*;

    #[tokio::test]
    async fn org_storage_layer_creates_in_memory() {
        let layer = OrgStorageLayer::new_in_memory().await.unwrap();
        // Verify tables exist by querying them.
        let count: (i64,) = sqlx::query_as("SELECT COUNT(*) FROM organizations")
            .fetch_one(layer.pool())
            .await
            .unwrap();
        assert_eq!(count.0, 0);
    }

    #[tokio::test]
    async fn org_storage_layer_creates_on_disk() {
        let dir = tempfile::tempdir().unwrap();
        let db_path = dir.path().join("test_org.db");
        let layer = OrgStorageLayer::new(&db_path).await.unwrap();

        let count: (i64,) = sqlx::query_as("SELECT COUNT(*) FROM users")
            .fetch_one(layer.pool())
            .await
            .unwrap();
        assert_eq!(count.0, 0);
        assert!(db_path.exists());
    }

    /// The web and orchestrator containers open the same org.db at startup;
    /// both must come up when a new migration is pending.
    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn concurrent_opens_apply_each_migration_once() {
        for _ in 0..10 {
            let dir = tempfile::tempdir().unwrap();
            let db_path = dir.path().join("org.db");

            let opens: Vec<_> = (0..4)
                .map(|_| {
                    let path = db_path.clone();
                    tokio::spawn(async move { OrgStorageLayer::new(&path).await })
                })
                .collect();
            for open in opens {
                open.await.unwrap().unwrap();
            }
        }
    }

    #[tokio::test]
    async fn org_migrations_are_idempotent() {
        let layer = OrgStorageLayer::new_in_memory().await.unwrap();
        // Running migrations again should not fail.
        run_org_migrations(layer.pool()).await.unwrap();
    }

    // -- 006_integrations --

    async fn seeded() -> OrgStorageLayer {
        let layer = OrgStorageLayer::new_in_memory().await.unwrap();
        for sql in [
            "INSERT INTO organizations (id, name, slug) VALUES ('org_1', 'Acme', 'acme')",
            "INSERT INTO users (id, org_id, email) VALUES ('usr_1', 'org_1', 'a@x.io')",
            "INSERT INTO spaces (id, org_id, name, slug) VALUES ('sp_1', 'org_1', 'Eng', 'eng')",
        ] {
            sqlx::query(sql).execute(layer.pool()).await.unwrap();
        }
        layer
    }

    async fn insert_integration(
        layer: &OrgStorageLayer,
        id: &str,
        layer_kind: &str,
        space_id: Option<&str>,
        owner: Option<&str>,
        slug: &str,
    ) -> Result<(), sqlx::Error> {
        sqlx::query(
            "INSERT INTO integrations
               (id, org_id, layer, space_id, owner_user_id, connect_url, slug, name,
                auth_kind, credential_mode)
             VALUES (?, 'org_1', ?, ?, ?, 'https://mcp.example.com', ?, 'Example', 'none', 'per_user')",
        )
        .bind(id)
        .bind(layer_kind)
        .bind(space_id)
        .bind(owner)
        .bind(slug)
        .execute(layer.pool())
        .await
        .map(|_| ())
    }

    #[tokio::test]
    async fn integrations_accept_a_valid_row_per_layer() {
        let layer = seeded().await;
        insert_integration(&layer, "int_o", "org", None, None, "linear")
            .await
            .unwrap();
        insert_integration(&layer, "int_s", "space", Some("sp_1"), None, "linear")
            .await
            .unwrap();
        insert_integration(&layer, "int_u", "user", None, Some("usr_1"), "linear")
            .await
            .unwrap();
    }

    #[tokio::test]
    async fn integrations_reject_layer_owner_mismatch() {
        let layer = seeded().await;
        insert_integration(&layer, "ok", "org", None, None, "ok")
            .await
            .unwrap();
        let cases = [
            ("space without space_id", "space", None, None),
            ("space with owner", "space", Some("sp_1"), Some("usr_1")),
            ("user without owner", "user", None, None),
            ("user with space", "user", Some("sp_1"), Some("usr_1")),
            ("org with space", "org", Some("sp_1"), None),
            ("org with owner", "org", None, Some("usr_1")),
            ("unknown layer", "team", None, None),
        ];
        for (name, kind, space, owner) in cases {
            let res = insert_integration(&layer, "bad", kind, space, owner, "bad").await;
            assert!(res.is_err(), "{name} must be rejected");
        }
    }

    #[tokio::test]
    async fn integrations_reject_duplicate_slug_within_layer_and_owner() {
        let layer = seeded().await;
        insert_integration(&layer, "a", "org", None, None, "linear")
            .await
            .unwrap();
        assert!(
            insert_integration(&layer, "b", "org", None, None, "linear")
                .await
                .is_err(),
            "duplicate org-layer slug (NULL owners must still collide)"
        );
        insert_integration(&layer, "c", "space", Some("sp_1"), None, "linear")
            .await
            .unwrap();
        assert!(
            insert_integration(&layer, "d", "space", Some("sp_1"), None, "linear")
                .await
                .is_err()
        );
        insert_integration(&layer, "e", "user", None, Some("usr_1"), "linear")
            .await
            .unwrap();
        assert!(
            insert_integration(&layer, "f", "user", None, Some("usr_1"), "linear")
                .await
                .is_err()
        );
    }

    #[tokio::test]
    async fn deleting_an_integration_cascades_to_children() {
        let layer = seeded().await;
        insert_integration(&layer, "int_o", "org", None, None, "linear")
            .await
            .unwrap();
        for sql in [
            "INSERT INTO integration_space_access (integration_id, space_id, mode) VALUES ('int_o', 'sp_1', 'allow')",
            "INSERT INTO integration_credentials (integration_id, kind, ciphertext, nonce, key_id, updated_at)
             VALUES ('int_o', 'header', x'00', x'00', 'k', '2026-01-01T00:00:00Z')",
            "INSERT INTO integration_oauth_states (state_hash, integration_id, pkce_verifier_ct, pkce_verifier_nonce, pkce_verifier_key_id, created_at)
             VALUES ('h', 'int_o', x'00', x'00', 'k', '2026-01-01T00:00:00Z')",
        ] {
            sqlx::query(sql).execute(layer.pool()).await.unwrap();
        }
        sqlx::query("DELETE FROM integrations WHERE id = 'int_o'")
            .execute(layer.pool())
            .await
            .unwrap();
        for sql in [
            "SELECT COUNT(*) FROM integration_space_access",
            "SELECT COUNT(*) FROM integration_credentials",
            "SELECT COUNT(*) FROM integration_oauth_states",
        ] {
            let n: i64 = sqlx::query_scalar(sql)
                .fetch_one(layer.pool())
                .await
                .unwrap();
            assert_eq!(n, 0, "{sql} must be empty after cascade");
        }
    }

    // -- 011_integration_tool_policies --

    #[tokio::test]
    async fn a_database_at_the_previous_version_gains_the_tool_tables_and_keeps_its_rows() {
        let pool = SqlitePool::connect("sqlite::memory:").await.unwrap();
        let previous: Vec<_> = ORG_MIGRATIONS
            .iter()
            .copied()
            .filter(|(name, _)| *name < "011")
            .collect();
        crate::migrate::apply_migrations(&pool, &previous, &[])
            .await
            .unwrap();
        let layer = OrgStorageLayer { pool };
        for sql in [
            "INSERT INTO organizations (id, name, slug) VALUES ('org_1', 'Acme', 'acme')",
            "INSERT INTO integrations
               (id, org_id, layer, connect_url, slug, name, auth_kind, credential_mode, trust)
             VALUES ('int_o', 'org_1', 'org', 'https://x.io', 'gh', 'GH', 'none', 'shared', 'trust')",
        ] {
            sqlx::query(sql).execute(layer.pool()).await.unwrap();
        }

        run_org_migrations(layer.pool()).await.unwrap();

        let trust: String = sqlx::query_scalar("SELECT trust FROM integrations")
            .fetch_one(layer.pool())
            .await
            .unwrap();
        assert_eq!(trust, "trust");
        for sql in [
            "SELECT COUNT(*) FROM integration_tool_policies",
            "SELECT COUNT(*) FROM integration_tools",
        ] {
            let n: i64 = sqlx::query_scalar(sql)
                .fetch_one(layer.pool())
                .await
                .unwrap();
            assert_eq!(n, 0, "{sql}");
        }
    }

    #[tokio::test]
    async fn a_space_row_cannot_hold_allow() {
        let layer = seeded().await;
        insert_integration(&layer, "int_o", "org", None, None, "gh")
            .await
            .unwrap();
        let insert = |space: Option<&'static str>, policy: &'static str| {
            sqlx::query(
                "INSERT INTO integration_tool_policies
                   (integration_id, space_id, tool_name, policy, updated_at)
                 VALUES ('int_o', ?, 'a', ?, '2026-01-01T00:00:00Z')",
            )
            .bind(space)
            .bind(policy)
            .execute(layer.pool())
        };
        assert!(insert(Some("sp_1"), "allow").await.is_err());
        insert(Some("sp_1"), "ask").await.unwrap();
        insert(None, "allow").await.unwrap();
        assert!(
            insert(None, "block").await.is_err(),
            "one own setting per tool"
        );
        assert!(insert(None, "maybe").await.is_err());
    }

    #[tokio::test]
    async fn shared_credential_is_unique_per_integration() {
        let layer = seeded().await;
        insert_integration(&layer, "int_o", "org", None, None, "linear")
            .await
            .unwrap();
        let insert = "INSERT INTO integration_credentials (integration_id, subject_user_id, kind, ciphertext, nonce, key_id, updated_at)
             VALUES ('int_o', ?, 'header', x'00', x'00', 'k', '2026-01-01T00:00:00Z')";
        sqlx::query(insert)
            .bind(None::<&str>)
            .execute(layer.pool())
            .await
            .unwrap();
        assert!(
            sqlx::query(insert)
                .bind(None::<&str>)
                .execute(layer.pool())
                .await
                .is_err(),
            "second shared credential (NULL subject) must collide"
        );
        sqlx::query(insert)
            .bind("usr_1")
            .execute(layer.pool())
            .await
            .unwrap();
    }

    // -- 012_api_key_columns --

    /// An org database whose migrations before `012` ran in the order of
    /// `names`, holding one org and one user.
    async fn before_the_column_fix(names: &[&str]) -> OrgStorageLayer {
        let pool = SqlitePool::connect("sqlite::memory:").await.unwrap();
        let steps: Vec<_> = names
            .iter()
            .map(|prefix| {
                *ORG_MIGRATIONS
                    .iter()
                    .find(|(name, _)| name.starts_with(prefix))
                    .unwrap()
            })
            .collect();
        crate::migrate::apply_migrations(&pool, &steps, &[])
            .await
            .unwrap();
        for sql in [
            "INSERT INTO organizations (id, name, slug) VALUES ('org_1', 'Acme', 'acme')",
            "INSERT INTO users (id, org_id, email, name) VALUES ('usr_1', 'org_1', 'a@x.io', 'A')",
        ] {
            sqlx::query(sql).execute(&pool).await.unwrap();
        }
        OrgStorageLayer { pool }
    }

    fn key(id: &str) -> ApiKeyRecord {
        ApiKeyRecord {
            id: id.into(),
            user_id: UserId::from("usr_1"),
            name: "ci".into(),
            key_hash: format!("hash-{id}"),
            key_prefix: "abcdefgh".into(),
            org_id: OrgId::from("org_1"),
            space_roles: HashMap::from([(SpaceId::from("sp_1"), Role::Member)]),
            scopes: vec![Scope::new(ResourceKind::Conversations, Action::Write)],
            expires_at: Some(chrono::DateTime::UNIX_EPOCH),
            created_at: chrono::DateTime::UNIX_EPOCH,
        }
    }

    /// Store, read back, list and revoke a key.
    async fn assert_takes_keys(layer: &OrgStorageLayer) {
        let keys = layer.api_key_store();
        let user = UserId::from("usr_1");
        keys.store_key(key("new")).await.unwrap();

        let found = keys.get_by_hash("hash-new").await.unwrap().unwrap();
        assert_eq!(found.space_roles, key("new").space_roles);
        assert_eq!(found.scopes, key("new").scopes);
        assert_eq!(found.expires_at, key("new").expires_at);
        let listed = keys.list_for_user(&user).await.unwrap();
        assert!(listed.iter().any(|k| k.id == "new"));

        assert!(keys.revoke("new", &user).await.unwrap());
        assert!(keys.get_by_hash("hash-new").await.unwrap().is_none());
    }

    /// Every release created `api_keys` from `002`, which the later `003`
    /// left alone.
    #[tokio::test]
    async fn an_existing_install_takes_api_keys_after_the_upgrade() {
        let layer = before_the_column_fix(&[
            "001", "002", "003", "004", "006", "007", "008", "009", "010", "011",
        ])
        .await;

        run_org_migrations(layer.pool()).await.unwrap();

        assert_takes_keys(&layer).await;
    }

    #[tokio::test]
    async fn a_table_with_the_columns_of_003_keeps_its_keys() {
        let layer = before_the_column_fix(&["001", "003", "002"]).await;
        layer.api_key_store().store_key(key("old")).await.unwrap();

        run_org_migrations(layer.pool()).await.unwrap();

        let keys = layer.api_key_store();
        assert!(keys.get_by_hash("hash-old").await.unwrap().is_some());
        assert_takes_keys(&layer).await;
    }
}
