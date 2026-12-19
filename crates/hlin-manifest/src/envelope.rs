//! The one envelope left: `options.v1`, the choices a `select` parameter
//! offers.
//!
//! The shell draws no platform data (decision HLIN-A-0017). A panel is always
//! its platform's module, so the data envelopes (`scalar.v1`, `series.v1`,
//! `records.v1`, `status.v1`) are retired. `options.v1` stays because the shell
//! still draws a `select` control, and reads its choices from the platform.
//!
//! The document names its own type in an `envelope` field. The shell checks
//! that against `options.v1`, so an endpoint that returns something else is
//! caught by the data rather than trusted on its word.

use std::collections::BTreeMap;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// The largest envelope document the shell will read, in bytes.
pub const MAX_DOCUMENT_BYTES: usize = 1024 * 1024;

/// The `options.v1` vocabulary name.
pub const OPTIONS_V1: &str = "options.v1";

/// Every envelope name the shell knows.
pub const VOCABULARY: [&str; 1] = [OPTIONS_V1];

/// Whether a name is in the envelope vocabulary.
pub fn is_known(envelope: &str) -> bool {
    VOCABULARY.contains(&envelope)
}

/// A document the shell reads from a platform.
///
/// One variant: `options.v1`. It is still an enum tagged by `envelope`, so the
/// document carries its own name on the wire.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "envelope")]
pub enum Envelope {
    /// The choices a `select` parameter offers.
    #[serde(rename = "options.v1")]
    Options(Options),
}

impl Envelope {
    /// The vocabulary name this document declares itself to be.
    pub fn name(&self) -> &'static str {
        match self {
            Self::Options(_) => OPTIONS_V1,
        }
    }

    /// When the data was true, where the platform said so.
    pub fn as_of(&self) -> Option<DateTime<Utc>> {
        match self {
            Self::Options(inner) => inner.as_of,
        }
    }
}

/// The choices a `select` parameter offers.
///
/// Fetched with the viewer's forwarded identity, so two people may see
/// different options for the same panel (decision HLIN-A-0004).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Options {
    /// The choices. May be empty, which the control shows as "no options"
    /// rather than as a failure.
    pub options: Vec<Choice>,

    /// When this was true.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub as_of: Option<DateTime<Utc>>,

    /// Unknown fields, preserved.
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

/// One choice.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Choice {
    /// What is sent back to the platform. Unique within the document.
    pub value: String,

    /// What the person picking sees.
    pub label: String,

    /// Visual grouping only; carries no meaning to the platform.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub group: Option<String>,

    /// Unknown fields, preserved.
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}
