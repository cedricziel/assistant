//! Multi-tenant store traits and domain types.
//!
//! Defines backend-agnostic storage interfaces for organizations, users,
//! spaces, and memberships. Implementations live in the `assistant-storage`
//! crate (SQLite) or as in-memory stores for testing.

use std::collections::HashMap;
use std::sync::Mutex;

use anyhow::{Result, bail};
use async_trait::async_trait;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use crate::catalog::CatalogResourceType;
use crate::identity::{OrgId, Role, SpaceId, UserId};
use crate::integrations::Sealed;

// ---------------------------------------------------------------------------
// Domain types
// ---------------------------------------------------------------------------

/// An organization — the top-level multi-tenant namespace.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Organization {
    pub id: OrgId,
    pub name: String,
    pub slug: String,
    /// `"password"` or `"oidc"`.
    pub auth_mode: String,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

/// A user account within an organization.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct User {
    pub id: UserId,
    pub org_id: OrgId,
    pub email: String,
    pub name: String,
    /// Argon2id hash. Empty for OIDC-only users.
    #[serde(skip_serializing)]
    pub password_hash: String,
    /// OIDC identity provider issuer URL (if federated).
    pub idp_issuer: Option<String>,
    /// OIDC subject claim (unique ID at the IdP).
    pub idp_subject: Option<String>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

/// A space — a workspace within an organization.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Space {
    pub id: SpaceId,
    pub org_id: OrgId,
    pub name: String,
    pub slug: String,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

/// A user's membership in a space.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SpaceMembership {
    pub user_id: UserId,
    pub space_id: SpaceId,
    pub role: Role,
    pub created_at: DateTime<Utc>,
}

/// A resource published to the org-level catalog.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct CatalogItem {
    pub id: String,
    pub org_id: OrgId,
    pub resource_type: CatalogResourceType,
    /// Name/slug of the resource (e.g. skill name, template name).
    pub name: String,
    /// Human-readable description.
    pub description: String,
    pub created_at: DateTime<Utc>,
}

/// A space's subscription to a catalog item.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct CatalogSubscription {
    pub id: String,
    pub space_id: SpaceId,
    pub catalog_item_id: String,
    pub created_at: DateTime<Utc>,
}

/// A configured interface instance within a space.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct InterfaceInstance {
    pub id: String,
    pub org_id: OrgId,
    pub space_id: SpaceId,
    /// Interface type: `"slack"`, `"matrix"`, `"mattermost"`, etc.
    pub interface_type: String,
    /// JSON-encoded configuration (tokens, channels, etc.).
    pub config: String,
    pub created_at: DateTime<Utc>,
}

/// Binds a persona to an interface instance so the persona is reachable
/// through that interface.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PersonaBinding {
    pub id: String,
    pub space_id: SpaceId,
    pub persona_id: String,
    pub interface_instance_id: String,
    pub created_at: DateTime<Utc>,
}

/// Per-org OpenID Connect settings. An org with `auth_mode = "oidc"` signs
/// its users in through this identity provider.
///
/// The client secret is stored sealed; callers seal and open it with
/// [`oidc_client_secret_aad`](crate::integrations::oidc_client_secret_aad).
#[derive(Clone, Debug)]
pub struct OrgOidcConfig {
    pub org_id: OrgId,
    /// Issuer URL; discovery reads `{issuer_url}/.well-known/openid-configuration`.
    pub issuer_url: String,
    /// Our client_id registered with the IdP.
    pub client_id: String,
    /// `None` for public clients using PKCE.
    pub client_secret: Option<Sealed>,
    /// Create a user on first login instead of rejecting unknown identities.
    pub auto_provision: bool,
    /// Email domains allowed to sign in; empty allows any domain.
    pub allowed_email_domains: Vec<String>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

// ---------------------------------------------------------------------------
// Store traits
// ---------------------------------------------------------------------------

/// Organization CRUD operations.
#[async_trait]
pub trait OrgStore: Send + Sync {
    async fn create_org(&self, org: &Organization) -> Result<()>;
    async fn get_org(&self, id: &OrgId) -> Result<Option<Organization>>;
    async fn get_org_by_slug(&self, slug: &str) -> Result<Option<Organization>>;
    async fn update_org(&self, org: &Organization) -> Result<()>;
    async fn list_orgs(&self) -> Result<Vec<Organization>>;
}

/// What a bearer token must still agree with on every request: the user's org
/// and their session generation.
///
/// [`UserStore::bump_token_version`] advances the generation, which makes every
/// access token signed under an older one invalid.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SessionState {
    pub org_id: OrgId,
    pub token_version: u64,
}

/// User CRUD operations.
#[async_trait]
pub trait UserStore: Send + Sync {
    async fn create_user(&self, user: &User) -> Result<()>;
    async fn get_user(&self, id: &UserId) -> Result<Option<User>>;
    async fn get_user_by_email(&self, org_id: &OrgId, email: &str) -> Result<Option<User>>;
    async fn get_user_by_idp(&self, issuer: &str, subject: &str) -> Result<Option<User>>;
    async fn list_users(&self, org_id: &OrgId) -> Result<Vec<User>>;
    async fn update_user(&self, user: &User) -> Result<()>;
    async fn delete_user(&self, id: &UserId) -> Result<bool>;
    /// The user's org and session generation, or `None` if the user is gone.
    async fn session_state(&self, id: &UserId) -> Result<Option<SessionState>>;
    /// Invalidate every access token issued to the user so far. Returns
    /// `false` if the user does not exist.
    async fn bump_token_version(&self, id: &UserId) -> Result<bool>;
}

/// Space CRUD operations.
#[async_trait]
pub trait SpaceStore: Send + Sync {
    async fn create_space(&self, space: &Space) -> Result<()>;
    async fn get_space(&self, id: &SpaceId) -> Result<Option<Space>>;
    async fn list_spaces(&self, org_id: &OrgId) -> Result<Vec<Space>>;
    async fn update_space(&self, space: &Space) -> Result<()>;
    async fn delete_space(&self, id: &SpaceId) -> Result<bool>;
}

/// Space membership operations.
#[async_trait]
pub trait MembershipStore: Send + Sync {
    async fn add_membership(&self, membership: &SpaceMembership) -> Result<()>;
    async fn remove_membership(&self, user_id: &UserId, space_id: &SpaceId) -> Result<bool>;
    async fn get_memberships_for_user(&self, user_id: &UserId) -> Result<Vec<SpaceMembership>>;
    async fn get_members_of_space(&self, space_id: &SpaceId) -> Result<Vec<SpaceMembership>>;
    /// Build a `HashMap<SpaceId, Role>` for use in [`AuthContext`](crate::auth::AuthContext).
    async fn get_space_roles(&self, user_id: &UserId) -> Result<HashMap<SpaceId, Role>> {
        let memberships = self.get_memberships_for_user(user_id).await?;
        Ok(memberships
            .into_iter()
            .map(|m| (m.space_id, m.role))
            .collect())
    }
}

/// Org-level catalog item CRUD.
#[async_trait]
pub trait CatalogItemStore: Send + Sync {
    async fn create_item(&self, item: &CatalogItem) -> Result<()>;
    async fn get_item(&self, id: &str) -> Result<Option<CatalogItem>>;
    async fn list_items(
        &self,
        org_id: &OrgId,
        resource_type: Option<&CatalogResourceType>,
    ) -> Result<Vec<CatalogItem>>;
    async fn delete_item(&self, id: &str) -> Result<bool>;
}

/// Space-level catalog subscriptions.
#[async_trait]
pub trait CatalogSubscriptionStore: Send + Sync {
    async fn create_subscription(&self, sub: &CatalogSubscription) -> Result<()>;
    async fn get_subscription(&self, id: &str) -> Result<Option<CatalogSubscription>>;
    async fn list_subscriptions(&self, space_id: &SpaceId) -> Result<Vec<CatalogSubscription>>;
    async fn delete_subscription(&self, id: &str) -> Result<bool>;
}

/// Per-space interface instance management.
#[async_trait]
pub trait InterfaceInstanceStore: Send + Sync {
    async fn create_instance(&self, instance: &InterfaceInstance) -> Result<()>;
    async fn get_instance(&self, id: &str) -> Result<Option<InterfaceInstance>>;
    async fn list_instances(&self, space_id: &SpaceId) -> Result<Vec<InterfaceInstance>>;
    async fn delete_instance(&self, id: &str) -> Result<bool>;
}

/// Persona ↔ interface instance bindings.
#[async_trait]
pub trait BindingStore: Send + Sync {
    async fn create_binding(&self, binding: &PersonaBinding) -> Result<()>;
    async fn get_binding(&self, id: &str) -> Result<Option<PersonaBinding>>;
    async fn list_bindings(&self, space_id: &SpaceId) -> Result<Vec<PersonaBinding>>;
    async fn delete_binding(&self, id: &str) -> Result<bool>;
}

/// Per-org OIDC settings, at most one per org.
#[async_trait]
pub trait OrgOidcConfigStore: Send + Sync {
    async fn get_oidc_config(&self, org_id: &OrgId) -> Result<Option<OrgOidcConfig>>;
    async fn upsert_oidc_config(&self, config: &OrgOidcConfig) -> Result<()>;
    async fn delete_oidc_config(&self, org_id: &OrgId) -> Result<bool>;
}

// ---------------------------------------------------------------------------
// In-memory implementations (for tests and single-process deployments)
// ---------------------------------------------------------------------------

/// In-memory organization store.
#[derive(Default)]
pub struct InMemoryOrgStore {
    orgs: Mutex<Vec<Organization>>,
}

#[async_trait]
impl OrgStore for InMemoryOrgStore {
    async fn create_org(&self, org: &Organization) -> Result<()> {
        let mut orgs = self
            .orgs
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if orgs.iter().any(|o| o.id == org.id) {
            bail!("organization already exists: {}", org.id);
        }
        if orgs.iter().any(|o| o.slug == org.slug) {
            bail!("organization slug already taken: {}", org.slug);
        }
        orgs.push(org.clone());
        Ok(())
    }

    async fn get_org(&self, id: &OrgId) -> Result<Option<Organization>> {
        Ok(self
            .orgs
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .iter()
            .find(|o| o.id == *id)
            .cloned())
    }

    async fn get_org_by_slug(&self, slug: &str) -> Result<Option<Organization>> {
        Ok(self
            .orgs
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .iter()
            .find(|o| o.slug == slug)
            .cloned())
    }

    async fn update_org(&self, org: &Organization) -> Result<()> {
        let mut orgs = self
            .orgs
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if let Some(existing) = orgs.iter_mut().find(|o| o.id == org.id) {
            *existing = org.clone();
            Ok(())
        } else {
            bail!("organization not found: {}", org.id)
        }
    }

    async fn list_orgs(&self) -> Result<Vec<Organization>> {
        Ok(self
            .orgs
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone())
    }
}

/// In-memory user store.
#[derive(Default)]
pub struct InMemoryUserStore {
    users: Mutex<Vec<User>>,
    token_versions: Mutex<HashMap<UserId, u64>>,
}

#[async_trait]
impl UserStore for InMemoryUserStore {
    async fn create_user(&self, user: &User) -> Result<()> {
        let mut users = self
            .users
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if users.iter().any(|u| u.id == user.id) {
            bail!("user already exists: {}", user.id);
        }
        if users
            .iter()
            .any(|u| u.org_id == user.org_id && u.email == user.email)
        {
            bail!("email already registered in org: {}", user.email);
        }
        users.push(user.clone());
        Ok(())
    }

    async fn get_user(&self, id: &UserId) -> Result<Option<User>> {
        Ok(self
            .users
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .iter()
            .find(|u| u.id == *id)
            .cloned())
    }

    async fn get_user_by_email(&self, org_id: &OrgId, email: &str) -> Result<Option<User>> {
        Ok(self
            .users
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .iter()
            .find(|u| u.org_id == *org_id && u.email == email)
            .cloned())
    }

    async fn get_user_by_idp(&self, issuer: &str, subject: &str) -> Result<Option<User>> {
        Ok(self
            .users
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .iter()
            .find(|u| {
                u.idp_issuer.as_deref() == Some(issuer) && u.idp_subject.as_deref() == Some(subject)
            })
            .cloned())
    }

    async fn list_users(&self, org_id: &OrgId) -> Result<Vec<User>> {
        Ok(self
            .users
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .iter()
            .filter(|u| u.org_id == *org_id)
            .cloned()
            .collect())
    }

    async fn update_user(&self, user: &User) -> Result<()> {
        let mut users = self
            .users
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if let Some(existing) = users.iter_mut().find(|u| u.id == user.id) {
            *existing = user.clone();
            Ok(())
        } else {
            bail!("user not found: {}", user.id)
        }
    }

    async fn delete_user(&self, id: &UserId) -> Result<bool> {
        let mut users = self
            .users
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let len_before = users.len();
        users.retain(|u| u.id != *id);
        Ok(users.len() < len_before)
    }

    async fn session_state(&self, id: &UserId) -> Result<Option<SessionState>> {
        let Some(org_id) = self
            .users
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .iter()
            .find(|u| u.id == *id)
            .map(|u| u.org_id.clone())
        else {
            return Ok(None);
        };
        let token_version = self
            .token_versions
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .get(id)
            .copied()
            .unwrap_or(0);
        Ok(Some(SessionState {
            org_id,
            token_version,
        }))
    }

    async fn bump_token_version(&self, id: &UserId) -> Result<bool> {
        let exists = self
            .users
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .iter()
            .any(|u| u.id == *id);
        if exists {
            *self
                .token_versions
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .entry(id.clone())
                .or_insert(0) += 1;
        }
        Ok(exists)
    }
}

/// In-memory space store.
#[derive(Default)]
pub struct InMemorySpaceStore {
    spaces: Mutex<Vec<Space>>,
}

#[async_trait]
impl SpaceStore for InMemorySpaceStore {
    async fn create_space(&self, space: &Space) -> Result<()> {
        let mut spaces = self
            .spaces
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if spaces.iter().any(|s| s.id == space.id) {
            bail!("space already exists: {}", space.id);
        }
        spaces.push(space.clone());
        Ok(())
    }

    async fn get_space(&self, id: &SpaceId) -> Result<Option<Space>> {
        Ok(self
            .spaces
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .iter()
            .find(|s| s.id == *id)
            .cloned())
    }

    async fn list_spaces(&self, org_id: &OrgId) -> Result<Vec<Space>> {
        Ok(self
            .spaces
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .iter()
            .filter(|s| s.org_id == *org_id)
            .cloned()
            .collect())
    }

    async fn update_space(&self, space: &Space) -> Result<()> {
        let mut spaces = self
            .spaces
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if let Some(existing) = spaces.iter_mut().find(|s| s.id == space.id) {
            *existing = space.clone();
            Ok(())
        } else {
            bail!("space not found: {}", space.id)
        }
    }

    async fn delete_space(&self, id: &SpaceId) -> Result<bool> {
        let mut spaces = self
            .spaces
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let len_before = spaces.len();
        spaces.retain(|s| s.id != *id);
        Ok(spaces.len() < len_before)
    }
}

/// In-memory membership store.
#[derive(Default)]
pub struct InMemoryMembershipStore {
    memberships: Mutex<Vec<SpaceMembership>>,
}

#[async_trait]
impl MembershipStore for InMemoryMembershipStore {
    async fn add_membership(&self, membership: &SpaceMembership) -> Result<()> {
        let mut memberships = self
            .memberships
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if memberships
            .iter()
            .any(|m| m.user_id == membership.user_id && m.space_id == membership.space_id)
        {
            bail!(
                "membership already exists: user {} in space {}",
                membership.user_id,
                membership.space_id
            );
        }
        memberships.push(membership.clone());
        Ok(())
    }

    async fn remove_membership(&self, user_id: &UserId, space_id: &SpaceId) -> Result<bool> {
        let mut memberships = self
            .memberships
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let len_before = memberships.len();
        memberships.retain(|m| !(m.user_id == *user_id && m.space_id == *space_id));
        Ok(memberships.len() < len_before)
    }

    async fn get_memberships_for_user(&self, user_id: &UserId) -> Result<Vec<SpaceMembership>> {
        Ok(self
            .memberships
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .iter()
            .filter(|m| m.user_id == *user_id)
            .cloned()
            .collect())
    }

    async fn get_members_of_space(&self, space_id: &SpaceId) -> Result<Vec<SpaceMembership>> {
        Ok(self
            .memberships
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .iter()
            .filter(|m| m.space_id == *space_id)
            .cloned()
            .collect())
    }
}
