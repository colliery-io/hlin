//! The Hlin contract crate.
//!
//! `hlin-manifest` is the executable form of the contracts that cross the
//! platform/shell boundary:
//!
//! - The **manifest**: the document each platform serves about itself at
//!   `/.well-known/hlin.json`. It declares where the platform's UI is: its
//!   navigation, its panels (each one a module), the parameters each module
//!   responds to, and lifecycle. It does not declare what the data is: the
//!   shell draws no platform data (decision HLIN-A-0017).
//! - **Contract identity**: the canonical form of what a manifest promises and
//!   the hash over it, which is how the shell notices that a contract moved
//!   without being told.
//! - **Diff classification**: whether a change was safe, and whether the
//!   platform declared it.
//! - The **`options.v1` envelope**: the choices of a `select` parameter, the
//!   one envelope left.
//!
//! Reading a manifest is *permissive*: unknown fields at every level are kept
//! rather than rejected, so a platform can add fields ahead of the shell, and a
//! platform that still sends fields this version removed is not malformed.
//! Judging one is *total*: no manifest, however wrong, produces a shell error.
//! A document that cannot be used at all degrades the platform to a plain link,
//! and a defect in one panel rejects that panel alone.
//!
//! ```
//! use hlin_manifest::{classify_diff, contract_hash, parse_str, validate};
//!
//! let document = r#"{
//!   "schema_version": 2,
//!   "contract_version": "1.0.0",
//!   "platform": { "id": "orebank", "name": "Orebank" },
//!   "assets": "/ui/",
//!   "panels": [{
//!     "key": "queue-depth",
//!     "title": "Queue depth",
//!     "ui": { "entry": "/ui/queue-depth/index.html", "bridge": 1 }
//!   }],
//!   "health": "api/health"
//! }"#;
//!
//! let manifest = parse_str(document).expect("readable");
//! let checked = validate(&manifest, "orebank");
//! assert!(checked.is_document_valid());
//! assert_eq!(checked.accepted_keys(), ["queue-depth"]);
//!
//! // A title is not contract: the same promise fingerprints the same.
//! let retitled = parse_str(&document.replace("Queue depth", "Depth")).expect("readable");
//! assert_eq!(contract_hash(&manifest), contract_hash(&retitled));
//! assert!(classify_diff(&manifest, &retitled).breaking().is_empty());
//! ```

#![warn(missing_docs)]

// The `options.v1` envelope and its limits. Always available, without the
// contract machinery.
pub mod envelope;
pub mod envelope_validate;

// Which bridge majors exist. Always available, because a module's SDK reads it
// and should not compile the contract machinery to learn one number.
pub mod bridge;

// What is promised: the manifest, its fingerprint, and the diff that enforces
// it. Behind the `contract` feature, which is on by default because the shell
// needs every bit of it. A consumer that only reads options turns it off and
// stops pulling `sha2`, `semver` and `serde_jcs`.
#[cfg(feature = "contract")]
pub mod canonical;
#[cfg(feature = "contract")]
pub mod diff;
#[cfg(feature = "contract")]
pub mod errors;
#[cfg(feature = "contract")]
pub mod manifest;
#[cfg(feature = "contract")]
pub mod params;
#[cfg(feature = "contract")]
pub mod path;
#[cfg(feature = "contract")]
pub mod validate;

#[cfg(all(test, feature = "contract"))]
mod tests;

pub use bridge::SUPPORTED_BRIDGE_MAJORS;
pub use envelope::Envelope;
pub use envelope_validate::{EnvelopeDefect, parse_envelope};

#[cfg(feature = "contract")]
pub use canonical::{CONTRACT_HASH_VERSION, ContractHash, contract_content, contract_hash};
#[cfg(feature = "contract")]
pub use diff::{Change, Class, DiffReport, ModuleSite, Verdict, classify_diff};
#[cfg(feature = "contract")]
pub use errors::{ParseError, parse, parse_str};
#[cfg(feature = "contract")]
pub use manifest::{
    Access, Lifecycle, LifecycleStatus, Manifest, ModuleUi, NavigationEntry, Panel, ParamDecl,
    Platform, Routes, SUPPORTED_SCHEMA_VERSION, WELL_KNOWN_PATH,
};
#[cfg(feature = "contract")]
pub use validate::{
    DocumentDefect, ModuleDefect, PanelDefect, PanelOutcome, RejectedNavigationModule,
    UnusableRoute, Validation, validate,
};
