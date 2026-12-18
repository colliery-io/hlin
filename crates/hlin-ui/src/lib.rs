//! Hlin's frontend, as a library.
//!
//! The composition machinery — the surface, the picker, the grid, the stream
//! client, the time controls, the module frames. The shell draws no platform
//! data (decision HLIN-A-0017): each panel and each page is a platform's
//! module. The look is a stylesheet of `--hlin-*` colours, which the shell
//! serves from its configuration. One front end ships in the image
//! (`crates/hlin-frontend`): it mounts [`app::App`], which takes no props. An
//! operator changes the look with configuration only (HLIN-A-0017, point 7).
//!
//! ```ignore
//! use hlin_ui::app::App;
//!
//! fn main() {
//!     leptos::mount::mount_to_body(|| leptos::view! { <App /> });
//! }
//! ```
//!
//! Two halves live here for two different reasons. [`content`], [`draft`], [`grid`],
//! [`route`] and [`state`] are free of the DOM and are tested on the host,
//! because the rules that are easiest to get wrong — where a dragged panel
//! lands, which frame is stale, when a silent stream becomes an absent one,
//! which page an address names — should not need a browser to check.
//! Everything else is wiring around them.

#![warn(missing_docs)]

/// The chrome this crate draws: the grid, the panel frames, the toolbar, the
/// placeholders, and a default, light and dark, for each `--hlin-*` colour.
///
/// Exposed as a string, and injected by [`app::App`] itself, because the
/// alternative does not work outside this repository. The stylesheet ships in
/// the crate, but a consumer cannot link to a file inside their registry cache
/// — the examples here did it with a relative path into the source tree, which
/// is available to exactly nobody who takes this crate as a dependency. A front
/// end built by following the documentation therefore rendered every panel
/// unstyled and stacked in a column, with no sign of what was wrong.
///
/// The theme stylesheet comes after this one and may set the colours; the
/// operator's brand stylesheet comes after both. The shell serves both, from
/// its configuration.
pub const APP_CSS: &str = include_str!("../app.css");

pub mod brand;
pub mod bridge;
pub mod content;
pub mod draft;
pub mod grid;
pub mod route;
pub mod scheme;
pub mod state;

// The browser half. Compiled everywhere, so a consumer building for `wasm32`
// gets it and the host build still type-checks what it can.
pub mod api;
pub mod app;
pub mod frame;
pub mod stream;

/// The stylesheet for the shell's own chrome: the bar, the picker, the grid.
///
/// Hlin's: the frame around the panels is this product's and ships with it.
pub const CHROME_CSS: &str = include_str!("../app.css");

pub use app::{App, Bar, Shell, SurfaceView};
pub use draft::LayoutDraft;
pub use state::SurfaceState;
