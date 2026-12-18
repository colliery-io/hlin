//! The Hlin composition shell.
//!
//! Hlin discovers what each platform declares it can show, renders every
//! declared panel through one design system, and lets a person arrange panels
//! from any platform into a surface they authored. Nothing crosses the boundary
//! except data and a declared view kind.
//!
//! This crate is the shell itself. Its components, as decomposed in
//! HLIN-I-0001:
//!
//! - **Manifest client** — fetches, parses, and validates one platform's
//!   manifest using the shell's own service identity, never a user's, and
//!   classifies failures as unreachable or malformed.
//! - **Registry** — holds the manifest sequence per platform behind a trait,
//!   computes contract identity, diffs successive contracts, and raises
//!   violations (decision HLIN-A-0002).
//! - **Surfaces** — one stream per surface to the browser, carrying `changed`
//!   only: from a platform's event stream, from a module's write, and for
//!   every panel when a platform's stream connects again (decision
//!   HLIN-A-0017). The shell fetches no panel data.
//! - **Layout engine** — user-authored surfaces: selection, arrangement, and
//!   persistence, with layouts personal or org-published and shared read-only
//!   with fork to edit (decision HLIN-A-0007).
//! - **Store** — Postgres, behind a trait that exists for testability rather
//!   than portability (decision HLIN-A-0006). Holds last-seen manifests so
//!   contract enforcement survives a restart, and holds layouts.
//!
//! The contracts live in `hlin-manifest`. The shell draws no platform data
//! (HLIN-A-0017): each panel is a platform's module.

pub mod auth;
pub mod bounded;
pub mod brand;
pub mod clients;
pub mod compressed;
pub mod config;
pub mod identity;
pub mod layouts;
pub mod manifest_client;
pub mod modules;
pub mod options;
pub mod registry;
pub mod server;
pub mod shell;
pub mod store;
pub mod stream;
pub mod surfaces;
pub mod visitor;

/// What Hlin is, in one line. Shown by the binary and by the shell's own
/// about page.
pub const TAGLINE: &str =
    "One place to work across many systems, assembled by the people who use them.";
