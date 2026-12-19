//! Checking an `options.v1` document.
//!
//! Two things are checked here that parsing alone cannot: that the document is
//! the type the caller expected, and that it is within its limits. An
//! over-limit document is refused, not cut short: a list that silently loses
//! its tail looks complete.

use std::collections::BTreeSet;
use std::fmt;

use crate::envelope::{Envelope, MAX_DOCUMENT_BYTES, Options};

/// The most choices one `options.v1` document may offer.
pub const MAX_OPTIONS: usize = 500;

/// Why an envelope document cannot be used. None of these is a shell error.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EnvelopeDefect {
    /// The document was larger than the shell will read.
    TooLarge {
        /// How big it was.
        bytes: usize,
        /// The most it may be.
        limit: usize,
    },
    /// The bytes were not readable as an envelope.
    Unreadable {
        /// What the parser said.
        reason: String,
    },
    /// The document names an envelope this shell does not know.
    UnknownEnvelope {
        /// The name it declared.
        declared: String,
    },
    /// The document is a different type from the one expected.
    Mismatch {
        /// What the caller expected.
        promised: String,
        /// What the endpoint returned.
        returned: String,
    },
    /// A collection was over its limit.
    OverLimit {
        /// Which collection.
        collection: &'static str,
        /// How many there were.
        count: usize,
        /// The most there may be.
        limit: usize,
    },
    /// A name that must be unique was used twice.
    Duplicate {
        /// What kind of name.
        collection: &'static str,
        /// The repeated name.
        name: String,
    },
}

impl fmt::Display for EnvelopeDefect {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::TooLarge { bytes, limit } => {
                write!(
                    formatter,
                    "document is {bytes} bytes, over the {limit} byte limit"
                )
            }
            Self::Unreadable { reason } => write!(formatter, "document is not readable: {reason}"),
            Self::UnknownEnvelope { declared } => {
                write!(
                    formatter,
                    "`{declared}` is not an envelope this shell knows"
                )
            }
            Self::Mismatch { promised, returned } => write!(
                formatter,
                "expected `{promised}` but the endpoint returned `{returned}`"
            ),
            Self::OverLimit {
                collection,
                count,
                limit,
            } => write!(formatter, "{count} {collection}, over the limit of {limit}"),
            Self::Duplicate { collection, name } => {
                write!(formatter, "{collection} `{name}` appears more than once")
            }
        }
    }
}

/// Read an envelope document and check it against the name the caller expects.
///
/// `promised` is the envelope name expected, today always `options.v1`. The
/// document's own `envelope` field must agree with it.
pub fn parse_envelope(bytes: &[u8], promised: &str) -> Result<Envelope, EnvelopeDefect> {
    if bytes.len() > MAX_DOCUMENT_BYTES {
        return Err(EnvelopeDefect::TooLarge {
            bytes: bytes.len(),
            limit: MAX_DOCUMENT_BYTES,
        });
    }

    if !crate::envelope::is_known(promised) {
        return Err(EnvelopeDefect::UnknownEnvelope {
            declared: promised.to_string(),
        });
    }

    let declared = declared_name(bytes)?;
    if declared != promised {
        return Err(EnvelopeDefect::Mismatch {
            promised: promised.to_string(),
            returned: declared,
        });
    }

    let envelope: Envelope =
        serde_json::from_slice(bytes).map_err(|error| EnvelopeDefect::Unreadable {
            reason: error.to_string(),
        })?;

    validate(&envelope)?;
    Ok(envelope)
}

/// The envelope name a document declares, read before it is parsed as one, so
/// a document of the wrong type is reported as a mismatch.
///
/// A retired name (`series.v1` and the others) is unknown here, as any other
/// name the shell does not know.
fn declared_name(bytes: &[u8]) -> Result<String, EnvelopeDefect> {
    let document: serde_json::Value =
        serde_json::from_slice(bytes).map_err(|error| EnvelopeDefect::Unreadable {
            reason: error.to_string(),
        })?;

    match document.get("envelope") {
        Some(serde_json::Value::String(name)) if crate::envelope::is_known(name) => {
            Ok(name.clone())
        }
        Some(serde_json::Value::String(name)) => Err(EnvelopeDefect::UnknownEnvelope {
            declared: name.clone(),
        }),
        Some(_) => Err(EnvelopeDefect::Unreadable {
            reason: "`envelope` is not a string".to_string(),
        }),
        None => Err(EnvelopeDefect::Unreadable {
            reason: "document does not declare an `envelope`".to_string(),
        }),
    }
}

/// Check a parsed envelope against its limits.
pub fn validate(envelope: &Envelope) -> Result<(), EnvelopeDefect> {
    match envelope {
        Envelope::Options(options) => validate_options(options),
    }
}

fn validate_options(document: &Options) -> Result<(), EnvelopeDefect> {
    if document.options.len() > MAX_OPTIONS {
        return Err(EnvelopeDefect::OverLimit {
            collection: "options",
            count: document.options.len(),
            limit: MAX_OPTIONS,
        });
    }

    let mut values = BTreeSet::new();
    for choice in &document.options {
        if !values.insert(choice.value.as_str()) {
            return Err(EnvelopeDefect::Duplicate {
                collection: "option",
                name: choice.value.clone(),
            });
        }
    }
    Ok(())
}
