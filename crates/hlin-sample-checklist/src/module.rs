//! This platform's own UI module, served as files under its `assets` prefix
//! (specification HLIN-S-0007, *Assets*).
//!
//! The module is built by Trunk from `module/` beside this crate into
//! `module/dist/`. The platform reads that directory once, at start, and
//! serves its files under [`ASSETS`]`items/` with
//! [`hlin_platform::ModuleFiles`]: in memory, found by exact name, hashed
//! names `immutable`, and an `ETag` on each file.
//!
//! Read from disk at start, not embedded: embedding would make the platform
//! binary depend on a WebAssembly build, so `cargo check` and `cargo test` of
//! the whole workspace would need Trunk and a finished module first. Read at
//! start, a checkout builds and tests without Trunk, and a platform started
//! with no module built still serves its manifest; the shell finds the entry
//! missing and says the panel cannot be shown.

use axum::extract::{Path, State};
use axum::http::HeaderMap;
use axum::response::Response;
pub use hlin_platform::ModuleFiles;

/// Where this platform's module assets live, relative to its base.
pub const ASSETS: &str = "/ui/";

/// The `items` panel's module: its entry document.
pub const ITEMS_ENTRY: &str = "/ui/items/index.html";

/// Where the module's files are served from, beneath its base.
pub const ITEMS_DIR: &str = "/ui/items/";

/// Where Trunk puts the built module, in this repository.
pub const BUILT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/module/dist");

/// `GET /ui/items/{file}`.
pub async fn asset(
    State(files): State<ModuleFiles>,
    Path(name): Path<String>,
    headers: HeaderMap,
) -> Response {
    files.serve(&name, &headers)
}
