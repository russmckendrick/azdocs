//! The shape of the two files in `data/sample/`.
//!
//! `contoso.toml` says what the company has, where, and how that changed;
//! `services.toml` says what Azure returns for each service. A new service is
//! an entry in one and a resource in the other, never Rust.

use std::collections::BTreeMap;

use serde::Deserialize;
use serde_json::{Map, Value};

use crate::error::SampleError;

pub type Values = Map<String, Value>;

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EstateFile {
    pub estate: Estate,
    /// Placeholders every entry can use.
    #[serde(default)]
    pub values: Values,
    /// Named lists for `each`.
    #[serde(default)]
    pub sets: BTreeMap<String, Vec<Values>>,
    #[serde(default)]
    pub management_groups: Vec<ManagementGroup>,
    pub subscriptions: Vec<SubscriptionEntry>,
    /// Oldest first; the last is the estate exactly as the rest describes it.
    pub snapshots: Vec<SnapshotEntry>,
    pub groups: Vec<GroupEntry>,
    /// Rows of Resource Graph's other tables: policy, Defender, backup, health.
    #[serde(default)]
    pub records: Vec<Item>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Estate {
    pub company: String,
    pub tenant_id: String,
    pub required_tags: Vec<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ManagementGroup {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub parent: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SubscriptionEntry {
    pub key: String,
    pub name: String,
    pub management_group: String,
    #[serde(default)]
    pub tags: Values,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SnapshotEntry {
    pub key: String,
    /// Days before the newest snapshot.
    pub days_ago: u32,
    pub notes: String,
    /// What this snapshot is the first to have.
    #[serde(default)]
    pub adds: Vec<String>,
    /// What the one before was the last to have.
    #[serde(default)]
    pub removes: Vec<String>,
    /// How things were until this snapshot.
    #[serde(default)]
    pub was: Vec<Was>,
    /// Queries that failed, with what Azure said.
    #[serde(default)]
    pub failed: BTreeMap<String, String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Was {
    #[serde(rename = "match")]
    pub matches: Vec<String>,
    #[serde(flatten)]
    pub fields: Values,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GroupEntry {
    pub name: String,
    pub subscription: String,
    pub location: String,
    #[serde(default)]
    pub tags: Values,
    #[serde(default)]
    pub each: Option<Each>,
    #[serde(default)]
    pub resources: Vec<Item>,
}

/// One resource, one use of a part, or one row of another table. Which it is
/// decides what the remaining fields may be, so they are checked on use.
#[derive(Debug, Clone, Deserialize)]
pub struct Item {
    #[serde(rename = "type", default)]
    pub azure_type: Option<String>,
    #[serde(default)]
    pub part: Option<String>,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub table: Option<String>,
    #[serde(default)]
    pub id: Option<String>,
    #[serde(default)]
    pub each: Option<Each>,
    /// Left out when this comes to nothing.
    #[serde(default)]
    pub when: Option<Value>,
    /// One row for every resource these patterns match.
    #[serde(rename = "for", default)]
    pub every: Vec<String>,
    #[serde(default)]
    pub except: Vec<String>,
    #[serde(flatten)]
    pub fields: Values,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(untagged)]
pub enum Each {
    /// A set's name, or `{parameter}` holding a list.
    Named(String),
    Listed(Vec<Values>),
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ServicesFile {
    /// What Azure returns for a type unless the estate says otherwise.
    pub types: BTreeMap<String, TypeEntry>,
    /// Several resources that always come together, such as a VM and its disks.
    #[serde(default)]
    pub parts: BTreeMap<String, Part>,
    /// Settings Azure repeats on the other end of a reference.
    #[serde(default)]
    pub links: Vec<Link>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct TypeEntry {
    /// Lists whose members are ARM children: each named member gets an id.
    #[serde(default)]
    pub children: Vec<String>,
    /// How the Cloud Adoption Framework begins this type's names.
    #[serde(default)]
    pub prefix: Prefixes,
    #[serde(flatten)]
    pub fields: Values,
}

/// One abbreviation, or one for each thing a type can be.
#[derive(Debug, Clone, Deserialize)]
#[serde(untagged)]
pub enum Prefixes {
    One(String),
    Any(Vec<String>),
}

impl Default for Prefixes {
    fn default() -> Self {
        Self::Any(Vec::new())
    }
}

impl Prefixes {
    pub fn as_slice(&self) -> &[String] {
        match self {
            Self::One(prefix) => std::slice::from_ref(prefix),
            Self::Any(prefixes) => prefixes,
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Part {
    /// Parameters with a default.
    #[serde(default)]
    pub params: Values,
    /// Parameters every use must give.
    #[serde(default)]
    pub needs: Vec<String>,
    pub items: Vec<Item>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Link {
    pub from: String,
    /// Dotted path to the id; `*` steps into a list.
    pub path: String,
    /// Dotted path on the resource it names.
    pub to: String,
    pub how: How,
    /// What to write there. `{from_resource}` is the resource with the
    /// reference, and `{from}` the member of it that holds the reference.
    #[serde(default)]
    pub value: Value,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum How {
    Set,
    Add,
    Count,
}

pub fn parse<T: serde::de::DeserializeOwned>(source: &str, file: &str) -> Result<T, SampleError> {
    toml::from_str(source).map_err(|source| SampleError::Parse {
        file: file.to_owned(),
        source: Box::new(source),
    })
}
