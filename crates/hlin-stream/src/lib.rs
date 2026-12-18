#![warn(missing_docs)]

//! The wire types Hlin's shell and browser share.
//!
//! Its own crate for one reason: these types are read by the shell *and* by
//! the browser, and the shell depends on sqlx, tokio and axum, none of which
//! build for `wasm32`. Keeping the wire shapes here means both sides read one
//! definition rather than two that drift.
//!
//! Two protocols live here. The stream, below, is what the shell pushes to a
//! browser watching a surface. [`layout`] is what the two say to each other
//! about the surface itself: the layout being composed, and the catalogue of
//! panels it can be composed from. [`streamed`] is how the shell hands its
//! page a module's streamed response, with the reason it ended. [`panel`] is
//! the state a panel is in, and what a person can ask of the shell.
//!
//! What travels from the shell to a browser: `changed` only. The shell draws
//! no platform data (decision HLIN-A-0017), so the stream carries no panel
//! state and no data. It tells a page that something on a platform whose
//! modules it shows has changed, and the page tells those modules.
//!
//! Additive, like the manifest: unknown fields are ignored and an unknown
//! frame type is skipped, so a browser and a shell of different vintages
//! interoperate.

pub mod layout;
pub mod panel;
pub mod streamed;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

/// The version of this protocol the shell speaks.
pub const PROTOCOL_VERSION: u32 = 1;

/// Where a `changed` frame's news came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ChangeOrigin {
    /// The platform's own event stream (HLIN-S-0006).
    Platform,
    /// One of the platform's modules, after a write, on any surface this shell
    /// serves (HLIN-S-0007).
    Module,
}

/// Something on a platform changed, for that platform's modules on this
/// surface.
///
/// The browser turns it into the module bridge's `changed` (HLIN-S-0007) for
/// every module of the platform it has mounted. Sent only to a surface whose
/// layout holds a panel of that platform.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ChangedFrame {
    /// The protocol this frame is written in.
    pub protocol_version: u32,
    /// The platform that changed.
    pub platform: String,
    /// The panel key the change concerns, as that platform's manifest names it.
    pub panel: String,
    /// The selections it was made under; empty means every instance.
    #[serde(default)]
    pub selections: std::collections::BTreeMap<String, Vec<String>>,
    /// Who said so.
    pub from: ChangeOrigin,
    /// For a module's change, the page that relayed it, which has already told
    /// its own modules and skips this frame. An opaque id the page chose; it
    /// names a page load and nothing else.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub page: Option<String>,
}

/// Anything the shell sends.
///
/// One kind today. An enum still, so a browser and a shell can add a kind
/// without changing how the other reads the ones it knows.
#[derive(Debug, Clone, PartialEq)]
pub enum Frame {
    /// Something on a platform whose modules are on this surface changed.
    Changed(ChangedFrame),
}

impl Frame {
    /// The server-sent event name, so a browser can ignore a type it does not
    /// know.
    pub fn event(&self) -> &'static str {
        match self {
            Self::Changed(_) => "changed",
        }
    }

    /// The frame as JSON.
    pub fn to_json(&self) -> String {
        match self {
            Self::Changed(frame) => serde_json::to_string(frame),
        }
        .unwrap_or_else(|_| "{}".to_string())
    }
}

/// What the page sends when one of its modules says it changed something
/// (`POST /api/stream/{surface}/changed`).
///
/// The platform is the frame's, which the page knows from its registry; a
/// module never names one.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ChangedRequest {
    /// The platform whose module wrote.
    pub platform: String,
    /// The panel the change concerns.
    pub panel: String,
    /// The selections it was made under.
    #[serde(default)]
    pub selections: std::collections::BTreeMap<String, Vec<String>>,
    /// The page relaying it, echoed in the frames so it can skip its own.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub page: Option<String>,
}

/// A window of time: the surface's time range, as the page resolves it.
///
/// Absolute instants. A module is told it as `context`, and a layout keeps it
/// ([`layout::SurfaceRange`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct TimeRange {
    /// Start.
    pub from: DateTime<Utc>,
    /// End.
    pub to: DateTime<Utc>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_changed_frame_is_its_own_event_and_says_where_it_came_from() {
        let frame = Frame::Changed(ChangedFrame {
            protocol_version: PROTOCOL_VERSION,
            platform: "checklist".into(),
            panel: "items".into(),
            selections: [("list".to_string(), vec!["team".to_string()])].into(),
            from: ChangeOrigin::Module,
            page: Some("p-1".into()),
        });

        // Its own event name, so a browser from before it existed never sees
        // it: an `EventSource` only delivers the names it listens for.
        assert_eq!(frame.event(), "changed");
        assert_eq!(
            serde_json::from_str::<serde_json::Value>(&frame.to_json()).unwrap(),
            serde_json::json!({
                "protocol_version": 1, "platform": "checklist", "panel": "items",
                "selections": { "list": ["team"] }, "from": "module", "page": "p-1"
            })
        );
    }

    #[test]
    fn a_platform_change_names_no_page_and_reads_without_selections() {
        let read: ChangedFrame = serde_json::from_value(serde_json::json!({
            "protocol_version": 1, "platform": "orebank", "panel": "batches",
            "from": "platform", "someday": true
        }))
        .unwrap();
        assert!(read.selections.is_empty());
        assert_eq!(read.from, ChangeOrigin::Platform);
        assert!(!Frame::Changed(read).to_json().contains("page"));
    }
}
