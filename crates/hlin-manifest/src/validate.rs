//! Checking a manifest, one panel at a time.
//!
//! Validation is deliberately two-tiered (specification HLIN-S-0001 REQ-3.2).
//! A defect that makes the document unusable as a whole degrades the platform
//! to a plain navigation link; a defect in one panel declaration rejects that
//! panel and nothing else. One typo must not take down a platform's other
//! panels.
//!
//! Nothing here returns an error in the ordinary sense. A manifest problem is
//! never a shell error: it is a classified outcome that the shell renders. The
//! reasons are structured so the registry can act on them without parsing a
//! message.

use std::collections::BTreeMap;
use std::fmt;

use crate::manifest::{
    Access, LifecycleStatus, Manifest, ModuleUi, Panel, SUPPORTED_BRIDGE_MAJORS,
    SUPPORTED_SCHEMA_VERSION,
};
use crate::params::{self, ParamDefect};
use crate::path::{self, PathDefect, PrefixDefect};

/// Why a manifest cannot be used at all.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DocumentDefect {
    /// `schema_version` was below 1, which no version of the format has used.
    InvalidSchemaVersion {
        /// What the document declared.
        declared: u32,
    },
    /// The manifest claims to belong to a platform other than the one whose
    /// base it was fetched from. Shell configuration is authoritative.
    PlatformIdMismatch {
        /// The identity the document claimed.
        declared: String,
        /// The identity configuration assigns to that base.
        expected: String,
    },
    /// `platform.id` is not a usable identifier.
    InvalidPlatformId {
        /// The identity the document claimed.
        declared: String,
    },
    /// The health endpoint could not be resolved against the platform base.
    InvalidHealthPath {
        /// The path as declared.
        declared: String,
        /// Why it was rejected.
        defect: PathDefect,
    },
}

impl fmt::Display for DocumentDefect {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidSchemaVersion { declared } => {
                write!(formatter, "schema_version {declared} is below 1")
            }
            Self::PlatformIdMismatch { declared, expected } => write!(
                formatter,
                "manifest declares platform `{declared}` but this base is configured as `{expected}`"
            ),
            Self::InvalidPlatformId { declared } => {
                write!(formatter, "`{declared}` is not a usable platform id")
            }
            Self::InvalidHealthPath { declared, defect } => {
                write!(formatter, "health path `{declared}`: {defect}")
            }
        }
    }
}

/// Why one panel declaration cannot be used.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PanelDefect {
    /// The key is not a usable identifier.
    InvalidKey {
        /// The key as declared.
        declared: String,
    },
    /// More than one panel claimed this key. Every claimant is rejected: the
    /// shell does not guess which one was meant.
    DuplicateKey {
        /// The contested key.
        key: String,
    },
    /// A required field was present but empty.
    EmptyField {
        /// Which field.
        field: &'static str,
    },
    /// The panel declared no module. A panel is always its platform's module
    /// (decision HLIN-A-0017): the shell has nothing else to draw it with.
    NoModule {
        /// The panel's key, so the refusal names it.
        key: String,
    },
    /// The panel's module cannot be hosted, so nothing can draw the panel.
    Module(ModuleDefect),
    /// A parameter declaration was unusable.
    InvalidParam(ParamDefect),
    /// The same parameter was declared twice on one panel.
    DuplicateParam {
        /// The parameter name.
        param: String,
        /// Its query key, where the parameter has one.
        id: Option<String>,
    },
    /// A deprecated panel did not say when its window ends.
    MissingSunset,
    /// A sunset date was given for a panel that is not deprecated.
    UnexpectedSunset,
    /// The named successor is not a panel in this manifest.
    UnknownSuccessor {
        /// The key the panel pointed at.
        successor: String,
    },
    /// A panel named itself as its own successor.
    SelfSuccessor,
}

impl fmt::Display for PanelDefect {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidKey { declared } => {
                write!(formatter, "`{declared}` is not a usable panel key")
            }
            Self::DuplicateKey { key } => {
                write!(formatter, "panel key `{key}` is declared more than once")
            }
            Self::EmptyField { field } => write!(formatter, "`{field}` is empty"),
            Self::NoModule { key } => write!(
                formatter,
                "panel `{key}` declares no `ui`; a panel is always its platform's module"
            ),
            Self::Module(defect) => write!(formatter, "module: {defect}"),
            Self::InvalidParam(defect) => write!(formatter, "parameter: {defect:?}"),
            Self::DuplicateParam {
                param,
                id: Some(id),
            } => {
                write!(
                    formatter,
                    "parameter `{param}` with id `{id}` is declared more than once"
                )
            }
            Self::DuplicateParam { param, id: None } => {
                write!(formatter, "parameter `{param}` is declared more than once")
            }
            Self::MissingSunset => formatter.write_str("deprecated panels must declare a sunset"),
            Self::UnexpectedSunset => {
                formatter.write_str("a sunset was declared for a panel that is not deprecated")
            }
            Self::UnknownSuccessor { successor } => {
                write!(
                    formatter,
                    "successor `{successor}` is not a panel in this manifest"
                )
            }
            Self::SelfSuccessor => formatter.write_str("a panel cannot be its own successor"),
        }
    }
}

/// Why a declared module cannot be hosted.
///
/// A module is refused on its own, apart from what it belongs to. A navigation
/// entry is still a link; a panel goes with its module.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ModuleDefect {
    /// The platform declared no usable `assets` prefix, so there is nowhere
    /// the shell may load a module's code from.
    NoAssets,
    /// The entry is not a usable path.
    InvalidEntry {
        /// The entry as declared.
        declared: String,
        /// Why it was rejected.
        defect: PrefixDefect,
    },
    /// The entry does not fall under the platform's `assets` prefix, so the
    /// shell would not serve it.
    EntryOutsideAssets {
        /// The entry as declared.
        entry: String,
        /// The platform's assets prefix.
        assets: String,
    },
    /// The module speaks a bridge major this shell does not.
    UnsupportedBridge {
        /// The major the module declared.
        declared: u32,
        /// The majors this shell supports.
        supported: Vec<u32>,
    },
    /// A page declared a parameter it cannot have. A page may declare
    /// `time_range` only: it has no place for a per-page control.
    InvalidPageParam(ParamDefect),
}

impl fmt::Display for ModuleDefect {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoAssets => {
                formatter.write_str("`ui` needs the platform to declare a usable `assets` prefix")
            }
            Self::InvalidEntry { declared, defect } => {
                write!(formatter, "entry `{declared}`: {defect}")
            }
            Self::EntryOutsideAssets { entry, assets } => write!(
                formatter,
                "entry `{entry}` does not fall under the assets prefix `{assets}`"
            ),
            Self::UnsupportedBridge {
                declared,
                supported,
            } => {
                let supported: Vec<String> =
                    supported.iter().map(|major| major.to_string()).collect();
                write!(
                    formatter,
                    "bridge major {declared} is not supported; this shell supports {}",
                    supported.join(", ")
                )
            }
            Self::InvalidPageParam(defect) => write!(formatter, "page parameter: {defect:?}"),
        }
    }
}

/// What became of one declared panel.
#[derive(Debug, Clone, PartialEq)]
pub struct PanelOutcome {
    /// Position in the manifest's `panels` array, so a rejected panel can be
    /// pointed at even when its key is the thing that is wrong.
    pub index: usize,
    /// The key it declared.
    pub key: String,
    /// Why it was rejected, if it was.
    pub defect: Option<PanelDefect>,
    /// Why its module cannot be hosted, if it declares one that cannot. When
    /// set, the panel is rejected too, as [`PanelDefect::Module`], unless an
    /// earlier defect was found first.
    pub module: Option<ModuleDefect>,
}

impl PanelOutcome {
    /// Whether this panel is usable.
    pub fn is_accepted(&self) -> bool {
        self.defect.is_none()
    }
}

/// The result of checking a manifest.
#[derive(Debug, Clone, PartialEq)]
pub struct Validation {
    /// Set when the document is unusable as a whole. When set, no panels were
    /// examined: the platform degrades to a plain link.
    pub document: Option<DocumentDefect>,
    /// One outcome per declared panel, in declaration order.
    pub panels: Vec<PanelOutcome>,
    /// Set when the manifest declares a newer format than this shell knows.
    /// Informational: known fields are honoured and unknown ones ignored.
    pub newer_schema_version: Option<u32>,

    /// Set when an event stream was declared and its path cannot be used.
    ///
    /// Informational, like the field above, and deliberately *not* a
    /// [`DocumentDefect`]. A bad `health` path rejects the document because the
    /// shell cannot tell whether the platform is alive; a bad `events` path
    /// costs nothing but the acceleration, because the shell was already
    /// correct without it (HLIN-S-0006 REQ-1.2).
    ///
    /// Rejecting the document would mean that adding an optional field wrong
    /// takes an entire platform offline — which would make this feature more
    /// dangerous to adopt than to skip, and is exactly backwards.
    pub unusable_events: Option<PathDefect>,

    /// Set when an `assets` prefix was declared and cannot be used.
    ///
    /// Informational for the reason `unusable_events` is: without assets the
    /// platform's modules cannot be hosted, and each one says so in its own
    /// outcome, but its links are exactly as good as they were.
    pub unusable_assets: Option<PrefixDefect>,

    /// Every declared route prefix that cannot be used. The shell forwards
    /// nothing under one of these; the platform's other prefixes still work.
    pub unusable_routes: Vec<UnusableRoute>,

    /// Every navigation entry whose module cannot be hosted. The entry itself
    /// stays, as a link to its `path`.
    pub rejected_navigation_modules: Vec<RejectedNavigationModule>,
}

/// A route prefix that cannot be used.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnusableRoute {
    /// Whether it was declared for reads or writes.
    pub access: Access,
    /// The prefix as declared.
    pub prefix: String,
    /// Why it was rejected.
    pub defect: PrefixDefect,
}

/// A navigation entry's module that cannot be hosted.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RejectedNavigationModule {
    /// Position in the manifest's `navigation` array.
    pub index: usize,
    /// The entry's path, which is how a person would find it.
    pub path: String,
    /// Why its module was rejected.
    pub defect: ModuleDefect,
}

impl Validation {
    /// Whether the document itself is usable.
    pub fn is_document_valid(&self) -> bool {
        self.document.is_none()
    }

    /// The keys of every panel that may be offered to users.
    pub fn accepted_keys(&self) -> Vec<&str> {
        self.panels
            .iter()
            .filter(|outcome| outcome.is_accepted())
            .map(|outcome| outcome.key.as_str())
            .collect()
    }

    /// Every panel that was rejected, with its reason.
    pub fn rejected(&self) -> Vec<(&str, &PanelDefect)> {
        self.panels
            .iter()
            .filter_map(|outcome| {
                outcome
                    .defect
                    .as_ref()
                    .map(|defect| (outcome.key.as_str(), defect))
            })
            .collect()
    }
}

/// Check a manifest fetched from the base that configuration assigns to
/// `expected_platform_id`.
///
/// Validation needs no other platform's manifest and no shell state beyond the
/// vocabularies (NFR-1.1), so it is a pure function of the document and the
/// identity the shell expected.
pub fn validate(manifest: &Manifest, expected_platform_id: &str) -> Validation {
    let newer_schema_version =
        (manifest.schema_version > SUPPORTED_SCHEMA_VERSION).then_some(manifest.schema_version);

    if let Some(defect) = document_defect(manifest, expected_platform_id) {
        return Validation {
            document: Some(defect),
            panels: Vec::new(),
            newer_schema_version,
            unusable_events: None,
            unusable_assets: None,
            unusable_routes: Vec::new(),
            rejected_navigation_modules: Vec::new(),
        };
    }

    let (assets, unusable_assets) = match manifest.assets.as_deref() {
        None => (None, None),
        Some(declared) => match path::check_prefix(declared) {
            Ok(()) => (Some(declared), None),
            Err(defect) => (None, Some(defect)),
        },
    };

    let rejected_navigation_modules = manifest
        .navigation
        .iter()
        .enumerate()
        .filter_map(|(index, entry)| {
            let defect = module_defect(entry.ui.as_ref()?, assets)
                .or_else(|| page_param_defect(&entry.params))?;
            Some(RejectedNavigationModule {
                index,
                path: entry.path.clone(),
                defect,
            })
        })
        .collect();

    Validation {
        document: None,
        panels: panel_outcomes(manifest, assets),
        newer_schema_version,
        unusable_events: unusable_events(manifest),
        unusable_assets,
        unusable_routes: unusable_routes(manifest),
        rejected_navigation_modules,
    }
}

/// Every route prefix that cannot be used, in declaration order, reads first.
///
/// Informational rather than a document defect, for the reason an unusable
/// event stream is: a platform that gets one prefix wrong loses that prefix,
/// not its dashboards.
fn unusable_routes(manifest: &Manifest) -> Vec<UnusableRoute> {
    let Some(routes) = &manifest.routes else {
        return Vec::new();
    };
    Access::ALL
        .into_iter()
        .flat_map(|access| {
            routes.prefixes(access).iter().filter_map(move |prefix| {
                path::check_prefix(prefix)
                    .err()
                    .map(|defect| UnusableRoute {
                        access,
                        prefix: prefix.clone(),
                        defect,
                    })
            })
        })
        .collect()
}

/// Why a declared module cannot be hosted, given the platform's usable assets
/// prefix, if it has one.
fn module_defect(ui: &ModuleUi, assets: Option<&str>) -> Option<ModuleDefect> {
    let Some(assets) = assets else {
        return Some(ModuleDefect::NoAssets);
    };
    if let Err(defect) = path::check_file(&ui.entry) {
        return Some(ModuleDefect::InvalidEntry {
            declared: ui.entry.clone(),
            defect,
        });
    }
    if !path::falls_under(assets, &ui.entry) {
        return Some(ModuleDefect::EntryOutsideAssets {
            entry: ui.entry.clone(),
            assets: assets.to_string(),
        });
    }
    if !SUPPORTED_BRIDGE_MAJORS.contains(&ui.bridge) {
        return Some(ModuleDefect::UnsupportedBridge {
            declared: ui.bridge,
            supported: SUPPORTED_BRIDGE_MAJORS.to_vec(),
        });
    }
    None
}

/// Why a page's parameters cannot be used, if they cannot.
///
/// A page may declare `time_range`, the surface's one time range, which the
/// shell sends to its module. A `select` is a control drawn on a panel, and a
/// page has none, so it is refused.
fn page_param_defect(declared: &[crate::manifest::ParamDecl]) -> Option<ModuleDefect> {
    let mut seen: Vec<(String, Option<String>)> = Vec::new();
    for declaration in declared {
        if declaration.param != params::TIME_RANGE {
            return Some(ModuleDefect::InvalidPageParam(ParamDefect::NotOnPage {
                param: declaration.param.clone(),
            }));
        }
        if let Err(defect) = params::validate(&declaration.param, &declaration.config) {
            return Some(ModuleDefect::InvalidPageParam(defect));
        }
        let identity = declaration.identity();
        if seen.contains(&identity) {
            return Some(ModuleDefect::InvalidPageParam(ParamDefect::Duplicate {
                param: identity.0,
            }));
        }
        seen.push(identity);
    }
    None
}

/// Whether a declared event stream can be resolved against the platform base.
///
/// The same rule every other path in a manifest is held to (HLIN-S-0001
/// REQ-1.2): relative, no absolute or scheme-relative URLs, no `..`. A manifest
/// must never be able to point the shell outside the base it came from, and an
/// event stream is a held-open connection, which makes that matter more here
/// rather than less.
fn unusable_events(manifest: &Manifest) -> Option<PathDefect> {
    path::normalize(manifest.events.as_deref()?).err()
}

fn document_defect(manifest: &Manifest, expected_platform_id: &str) -> Option<DocumentDefect> {
    if manifest.schema_version < 1 {
        return Some(DocumentDefect::InvalidSchemaVersion {
            declared: manifest.schema_version,
        });
    }
    if !is_valid_key(&manifest.platform.id) {
        return Some(DocumentDefect::InvalidPlatformId {
            declared: manifest.platform.id.clone(),
        });
    }
    if manifest.platform.id != expected_platform_id {
        return Some(DocumentDefect::PlatformIdMismatch {
            declared: manifest.platform.id.clone(),
            expected: expected_platform_id.to_string(),
        });
    }
    if let Err(defect) = path::normalize(&manifest.health) {
        return Some(DocumentDefect::InvalidHealthPath {
            declared: manifest.health.clone(),
            defect,
        });
    }
    None
}

fn panel_outcomes(manifest: &Manifest, assets: Option<&str>) -> Vec<PanelOutcome> {
    let mut claims: BTreeMap<&str, usize> = BTreeMap::new();
    for panel in &manifest.panels {
        *claims.entry(panel.key.as_str()).or_insert(0) += 1;
    }

    let declared_keys: Vec<&str> = manifest
        .panels
        .iter()
        .map(|panel| panel.key.as_str())
        .collect();

    manifest
        .panels
        .iter()
        .enumerate()
        .map(|(index, panel)| {
            let contested = claims
                .get(panel.key.as_str())
                .is_some_and(|count| *count > 1);
            let module = panel.ui.as_ref().and_then(|ui| module_defect(ui, assets));
            let defect = if contested {
                Some(PanelDefect::DuplicateKey {
                    key: panel.key.clone(),
                })
            } else {
                panel_defect(panel, module.as_ref(), &declared_keys)
            };
            PanelOutcome {
                index,
                key: panel.key.clone(),
                defect,
                module,
            }
        })
        .collect()
}

fn panel_defect(
    panel: &Panel,
    module: Option<&ModuleDefect>,
    declared_keys: &[&str],
) -> Option<PanelDefect> {
    if !is_valid_key(&panel.key) {
        return Some(PanelDefect::InvalidKey {
            declared: panel.key.clone(),
        });
    }
    if panel.title.trim().is_empty() {
        return Some(PanelDefect::EmptyField { field: "title" });
    }

    // A panel is always its platform's module (HLIN-A-0017). Fields of
    // schema version 1 that described data the shell drew (`kind`, `envelope`,
    // `data`) are unknown fields now: they neither help nor hurt.
    if panel.ui.is_none() {
        return Some(PanelDefect::NoModule {
            key: panel.key.clone(),
        });
    }
    if let Some(defect) = module {
        return Some(PanelDefect::Module(defect.clone()));
    }

    let mut seen: Vec<(String, Option<String>)> = Vec::new();
    for declaration in &panel.params {
        if let Err(defect) = params::validate(&declaration.param, &declaration.config) {
            return Some(PanelDefect::InvalidParam(defect));
        }
        let identity = declaration.identity();
        if seen.contains(&identity) {
            return Some(PanelDefect::DuplicateParam {
                param: identity.0,
                id: identity.1,
            });
        }
        seen.push(identity);
    }

    match (panel.lifecycle.status, panel.lifecycle.sunset) {
        (LifecycleStatus::Deprecated, None) => return Some(PanelDefect::MissingSunset),
        (LifecycleStatus::Active, Some(_)) => return Some(PanelDefect::UnexpectedSunset),
        _ => {}
    }

    if let Some(successor) = &panel.lifecycle.successor {
        if successor == &panel.key {
            return Some(PanelDefect::SelfSuccessor);
        }
        if !declared_keys.contains(&successor.as_str()) {
            return Some(PanelDefect::UnknownSuccessor {
                successor: successor.clone(),
            });
        }
    }

    None
}

/// Whether a string is a usable identifier for a platform, a panel, or a
/// parameter's query key.
///
/// The pattern is `^[a-z0-9][a-z0-9-]{0,62}[a-z0-9]$`: lowercase alphanumerics
/// and hyphens, two to sixty-four characters, never starting or ending with a
/// hyphen. Identifiers appear in URLs, in layout references and in query
/// strings, so the set stays small enough to be unambiguous everywhere.
pub fn is_valid_key(key: &str) -> bool {
    let bytes = key.as_bytes();
    if bytes.len() < 2 || bytes.len() > 64 {
        return false;
    }
    let is_alphanumeric = |byte: u8| byte.is_ascii_lowercase() || byte.is_ascii_digit();
    if !is_alphanumeric(bytes[0]) || !is_alphanumeric(bytes[bytes.len() - 1]) {
        return false;
    }
    bytes[1..bytes.len() - 1]
        .iter()
        .all(|byte| is_alphanumeric(*byte) || *byte == b'-')
}
