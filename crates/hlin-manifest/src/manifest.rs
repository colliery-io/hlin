//! The manifest document: the contract each platform serves about itself.
//!
//! These types mirror specification HLIN-S-0001 field for field. They are
//! deliberately permissive on parse: unknown fields at every level are captured
//! rather than rejected, so a platform can add fields ahead of the shell without
//! coordinating an upgrade (REQ-1.3). Rules that a well-formed document must
//! satisfy are checked separately, in [`crate::validate`], so that one bad panel
//! rejects only itself.

use std::collections::BTreeMap;

use chrono::NaiveDate;
use semver::Version;
use serde::de::{Error as DeError, Unexpected};
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use serde_json::{Map, Value};

/// The manifest schema version this crate understands.
///
/// The shell accepts this version and every version below it. A manifest
/// declaring a higher version is read at this version: known fields are
/// honoured and unknown ones ignored (REQ-2.1).
///
/// Version 2 (HLIN-A-0017): a panel is always a module. `kind`, `envelope`,
/// `data`, `refresh_ms`, `pushed` and `component` are no longer part of a
/// panel, and every panel must declare `ui`. A version 1 manifest is still
/// read: the removed fields are ignored, and a panel without `ui` is refused.
pub const SUPPORTED_SCHEMA_VERSION: u32 = 2;

/// The well-known path, relative to a platform's base, where its manifest lives.
pub const WELL_KNOWN_PATH: &str = ".well-known/hlin.json";

pub use crate::bridge::SUPPORTED_BRIDGE_MAJORS;

/// A platform's manifest.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Manifest {
    /// Version of the document format. Monotonic, additive, shell-owned.
    pub schema_version: u32,

    /// The platform's own declared contract version. Majors declare breakage
    /// (decision HLIN-A-0002).
    pub contract_version: Version,

    /// Identity of the platform serving this document.
    pub platform: Platform,

    /// Navigation entries this platform contributes to the shell.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub navigation: Vec<NavigationEntry>,

    /// The panels this platform offers. This array is the contract.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub panels: Vec<Panel>,

    /// Health endpoint, relative to the platform base.
    pub health: String,

    /// Where this platform reports that a panel's data changed, relative to the
    /// platform base (specification HLIN-S-0006).
    ///
    /// Absent means this platform is polled and nothing changes for it, which is
    /// the whole adoption story: a platform that never hears of this field
    /// behaves exactly as it always did.
    ///
    /// Not contract, and excluded from the hash: the shell is correct without
    /// it, so adding, moving or withdrawing an event stream is not a breaking
    /// change and owes nobody a major version (decision HLIN-A-0011).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub events: Option<String>,

    /// Where this platform's module assets live, as one prefix relative to the
    /// platform base: `/ui/` (specification HLIN-S-0007, *Assets*).
    ///
    /// The shell serves a module's code from its own origin, fetching it from
    /// the platform as itself, and only from under this prefix. Declaring it is
    /// what lets a platform ship modules at all: every `ui.entry` must fall
    /// under it, and a `ui` on a platform without it is refused.
    ///
    /// Contract. A layout holding a module relies on its code being reachable,
    /// so narrowing or moving the prefix is breaking and widening it is not.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub assets: Option<String>,

    /// The platform routes its modules may call through the shell, by method
    /// (specification HLIN-S-0007, *The request proxy*).
    ///
    /// One set per platform rather than one per module: the platform authorizes
    /// every request itself, and does not need protecting from its own module.
    /// What the prefixes protect is everything the platform did *not* mean to
    /// expose to a page — its manifest, its health endpoint, its admin routes.
    ///
    /// Contract, for the reason `assets` is.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub routes: Option<Routes>,

    /// Fields this version of the crate does not know about, preserved so that
    /// re-serialising a manifest does not discard a newer platform's additions.
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

/// Identity of the platform serving a manifest.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Platform {
    /// Stable identifier. Shell configuration is authoritative; the manifest
    /// restates it so the document is self-describing (REQ-1.5).
    pub id: String,

    /// Human-readable display name.
    pub name: String,

    /// Icon name from the shared vocabulary.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon: Option<String>,

    /// Unknown fields, preserved.
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

/// The route prefixes a platform's modules may reach, split by what a request
/// may do.
///
/// `GET` and `HEAD` are reads and need a `read` prefix; `POST`, `PUT`, `PATCH`
/// and `DELETE` are writes and need a `write` prefix. They are declared apart
/// because a platform commonly lets a module read far more than it lets it
/// change, and the shell can then refuse a write before it costs the platform
/// anything.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Routes {
    /// Prefixes a module may read under: `/api/`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub read: Vec<String>,

    /// Prefixes a module may write under.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub write: Vec<String>,

    /// Unknown fields, preserved.
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

impl Routes {
    /// The prefixes declared for one kind of request.
    pub fn prefixes(&self, access: Access) -> &[String] {
        match access {
            Access::Read => &self.read,
            Access::Write => &self.write,
        }
    }
}

/// What a module's request may do to its platform, which decides the route
/// prefixes it must fall under.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Access {
    /// `GET` and `HEAD`.
    Read,
    /// `POST`, `PUT`, `PATCH` and `DELETE`.
    Write,
}

impl Access {
    /// Both, in a stable order.
    pub const ALL: [Access; 2] = [Access::Read, Access::Write];

    /// The field name under `routes`.
    pub fn as_str(self) -> &'static str {
        match self {
            Access::Read => "read",
            Access::Write => "write",
        }
    }
}

/// A UI module a platform ships for a panel or a navigation entry
/// (decision HLIN-A-0014).
///
/// The shell hosts it in a sandboxed frame and speaks to it over the bridge.
/// Nothing here is code: it says where the code is and which bridge it speaks,
/// and the shell decides whether and how to load it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ModuleUi {
    /// The module's entry document, relative to the platform base and under
    /// the platform's `assets` prefix: `/ui/items/index.html`.
    pub entry: String,

    /// The major version of the bridge this module speaks. The shell refuses a
    /// major it does not support rather than mount a module it cannot talk to.
    pub bridge: u32,

    /// Unknown fields, preserved.
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

/// One navigation entry contributed by a platform.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NavigationEntry {
    /// Display label.
    pub label: String,

    /// Target within the platform's own frontend, relative to its base.
    pub path: String,

    /// Icon name from the shared vocabulary.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon: Option<String>,

    /// Sort hint within the platform's group. The shell owns overall ordering.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub weight: i64,

    /// A module the shell hosts as this entry's page, instead of linking out
    /// to the platform's own frontend.
    ///
    /// An entry with a module keeps its `path`, which is still where the link
    /// goes when the module cannot be hosted. A module declared wrongly
    /// therefore costs the page, never the entry.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ui: Option<ModuleUi>,

    /// Shell-level controls this entry's module responds to. A page may
    /// declare `time_range` only (decision HLIN-A-0017, point 5). Read only
    /// with `ui`: an entry without a module is a link.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub params: Vec<ParamDecl>,

    /// Unknown fields, preserved.
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

fn is_zero(weight: &i64) -> bool {
    *weight == 0
}

/// One panel a platform offers.
///
/// A panel is always its platform's module (decision HLIN-A-0017). The
/// contract content of a panel is `key`, `ui`, `params` and `lifecycle`.
///
/// `ui` is optional in the type so that a panel without one is refused by
/// validation, which rejects that panel alone, rather than failing the parse
/// of the whole manifest.
///
/// Fields of schema version 1 that left the panel (`kind`, `envelope`,
/// `data`, `refresh_ms`, `pushed`, `component`) are read as unknown fields:
/// kept in `extra`, and ignored.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Panel {
    /// Stable panel identity, unique within the manifest. Layouts reference
    /// `platform.id/key`. Removing a key is breaking.
    pub key: String,

    /// Default title. Users override this per layout.
    pub title: String,

    /// Shown in the panel picker.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,

    /// The module that draws this panel. Required: validation refuses a panel
    /// without one. Contract: removing it, moving its entry or changing its
    /// bridge major is breaking.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ui: Option<ModuleUi>,

    /// Shell-level controls this panel responds to.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub params: Vec<ParamDecl>,

    /// Lifecycle status. Absent means active.
    #[serde(default)]
    pub lifecycle: Lifecycle,

    /// Unknown fields, preserved.
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

/// A parameter declaration: a name from the shared vocabulary, plus whatever
/// configuration that vocabulary entry defines.
///
/// Two forms are accepted on the wire. A bare string is shorthand for a
/// parameter that takes no configuration (`"time_range"`); an object names the
/// parameter in a `param` field and carries its configuration alongside
/// (`{"param": "select", "id": "cluster", ...}`). Both parse to this type, and
/// canonicalisation always uses the object form.
#[derive(Debug, Clone, PartialEq)]
pub struct ParamDecl {
    /// Parameter name from the shared vocabulary.
    pub param: String,

    /// Configuration defined by that parameter's vocabulary entry.
    pub config: Map<String, Value>,
}

impl ParamDecl {
    /// A parameter that takes no configuration.
    pub fn bare(param: impl Into<String>) -> Self {
        Self {
            param: param.into(),
            config: Map::new(),
        }
    }

    /// This declaration in its object form, the shape canonicalisation uses.
    pub fn to_object(&self) -> Value {
        let mut object = Map::new();
        object.insert("param".to_string(), Value::String(self.param.clone()));
        for (key, value) in &self.config {
            object.insert(key.clone(), value.clone());
        }
        Value::Object(object)
    }

    /// The value that identifies this parameter within a panel across
    /// revisions.
    ///
    /// A parameter that names a query key in an `id` field is identified by the
    /// pair, so that two `select` controls on one panel are distinguishable.
    /// Everything else is identified by name alone.
    pub fn identity(&self) -> (String, Option<String>) {
        let id = self
            .config
            .get("id")
            .and_then(Value::as_str)
            .map(str::to_string);
        (self.param.clone(), id)
    }
}

impl Serialize for ParamDecl {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        if self.config.is_empty() {
            serializer.serialize_str(&self.param)
        } else {
            self.to_object().serialize(serializer)
        }
    }
}

impl<'de> Deserialize<'de> for ParamDecl {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        match Value::deserialize(deserializer)? {
            Value::String(param) => Ok(Self::bare(param)),
            Value::Object(mut object) => {
                let param = match object.remove("param") {
                    Some(Value::String(param)) => param,
                    Some(other) => {
                        return Err(D::Error::invalid_type(
                            unexpected(&other),
                            &"a parameter name",
                        ));
                    }
                    None => {
                        return Err(D::Error::missing_field("param"));
                    }
                };
                Ok(Self {
                    param,
                    config: object,
                })
            }
            other => Err(D::Error::invalid_type(
                unexpected(&other),
                &"a parameter name or a parameter object",
            )),
        }
    }
}

fn unexpected(value: &Value) -> Unexpected<'_> {
    match value {
        Value::Null => Unexpected::Unit,
        Value::Bool(inner) => Unexpected::Bool(*inner),
        Value::Number(_) => Unexpected::Other("a number"),
        Value::String(inner) => Unexpected::Str(inner),
        Value::Array(_) => Unexpected::Seq,
        Value::Object(_) => Unexpected::Map,
    }
}

/// Where a panel sits in its life.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Lifecycle {
    /// Whether the panel is active or on its way out.
    pub status: LifecycleStatus,

    /// End of the deprecation window. Required when deprecated; past it, the
    /// panel is unavailable.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sunset: Option<NaiveDate>,

    /// The panel key that replaces this one, if there is one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub successor: Option<String>,

    /// Unknown fields, preserved.
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

impl Default for Lifecycle {
    fn default() -> Self {
        Self {
            status: LifecycleStatus::Active,
            sunset: None,
            successor: None,
            extra: BTreeMap::new(),
        }
    }
}

impl Lifecycle {
    /// Whether this panel has been deprecated.
    pub fn is_deprecated(&self) -> bool {
        self.status == LifecycleStatus::Deprecated
    }
}

/// The lifecycle states a panel can declare.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum LifecycleStatus {
    /// Offered normally.
    Active,
    /// Still served, but on a window that ends at `sunset`.
    Deprecated,
}

impl Manifest {
    /// The panel with this key, if the manifest declares one.
    pub fn panel(&self, key: &str) -> Option<&Panel> {
        self.panels.iter().find(|panel| panel.key == key)
    }
}
