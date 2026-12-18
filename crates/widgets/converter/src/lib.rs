//! Widget 19 of twenty ([[HLIN-I-0012]]): a unit converter, entirely local.
//!
//! Everything this widget does happens in its components, in the browser: the
//! units, the arithmetic and what the person typed. They make no requests at
//! all, as its own UI or as its module, so this server is only what serves
//! them: its own UI at the root, and what the shell needs to host the module
//! (the manifest, the module's files, health and the silent event stream,
//! all from `hlin_widget_support::router`). It has no routes of its own and
//! no state.
//!
//! Not shared: nothing is kept, so there is nothing to share. The module keeps
//! what the person typed across being scrolled away and back through the
//! bridge's `suspend` and `restored` state, which stays in the page.

use axum::Router;
use hlin_platform::Platform;
use hlin_widget_support::Widget;

/// The panel key, which is also the platform's default id.
pub const PANEL: &str = "converter";

/// What the shell is told about this widget.
pub fn widget() -> Widget {
    Widget {
        panel: PANEL,
        name: "Converter",
        icon: "calculator",
        title: "Unit converter",
        description: "Converts units in your browser; nothing is sent anywhere",
        shared: false,
        over_time: false,
        built: concat!(env!("CARGO_MANIFEST_DIR"), "/module/dist"),
    }
}

/// This widget's own routes: none. The module asks for nothing.
pub fn api() -> Router<Platform<()>> {
    Router::new()
}
