//! The shell's second contract: what a browser is told, and when.
//!
//! Specification HLIN-S-0003. The stream of a surface carries `changed` only
//! (decision HLIN-A-0017): news from a platform's event stream or from a
//! module's write, for the modules on the surface. Editing a layout is
//! ordinary request and response.
//!
//! The wire types live in `hlin-stream` so the browser can read the same
//! definitions the shell writes; this module is the machinery around them.

pub mod events;
pub mod live;
pub mod streams;

/// The wire types, re-exported so shell code has one place to look.
pub use hlin_stream as frame;

pub use hlin_stream::{ChangedFrame, Frame, PROTOCOL_VERSION};
