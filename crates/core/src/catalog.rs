//! The kinds of resource an organization shares through its catalog.

use serde::{Deserialize, Serialize};

/// The type of resource in the catalog.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CatalogResourceType {
    Skill,
    Template,
    Interface,
}

impl std::fmt::Display for CatalogResourceType {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Skill => f.write_str("skill"),
            Self::Template => f.write_str("template"),
            Self::Interface => f.write_str("interface"),
        }
    }
}
