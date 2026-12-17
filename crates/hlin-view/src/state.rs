//! The state a panel is in.
//!
//! The types moved to `hlin-stream` (HLIN-T-0123), because the shell's page
//! and a module's frame use them and this crate goes with the shell-drawn path
//! (HLIN-A-0017). Re-exported so the pack and the aggregator need no change
//! until they go.

pub use hlin_stream::panel::{Cause, PanelState};
