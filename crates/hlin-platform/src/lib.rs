//! The server side of a platform that Hlin hosts, on axum.
//!
//! A platform joins Hlin with this crate and a module (HLIN-A-0017, point 8).
//! This crate does what each platform must do so that the shell can host its
//! module:
//!
//! 1. **Serve under one base path** ([`Platform::router`], [`BASE`]). Any
//!    unknown path under it is 404, never a page of the platform's own UI.
//! 2. **Serve the manifest** at `/.well-known/hlin.json`, to anyone. Check it
//!    with [`defects`] before the platform starts.
//! 3. **Serve the module files** ([`ModuleFiles`], [`Platform::with_module`])
//!    from the directory of the panel's `ui.entry`, to anyone.
//! 4. **Check the token on each request** ([`Viewer`] for a read). A write
//!    ([`Write`]) needs a token bound to its method and path, so a read token
//!    from a log cannot make a write. Each token must name this platform as
//!    its audience. The rules are in `hlin-identity`.
//! 5. **Honour `Idempotency-Key`** ([`Platform::write`], [`idempotency`]).
//! 6. **Announce each change** on the event stream of the manifest
//!    ([`Platform::announce`], [`Change`]).
//! 7. **Refuse in words for a person** ([`Refusal`]).
//!
//! The crate decides nothing about who may do what. The handlers of the
//! platform decide, from the claims of the token and from their own data.
//!
//! The README has a platform of one panel.

pub mod files;
pub mod idempotency;
pub mod keys;
pub mod platform;

pub use files::ModuleFiles;
// The two crates a platform needs with this one, so that it names one Hlin
// crate on the server side.
pub use hlin_identity;
pub use hlin_identity::Claims;
pub use hlin_manifest;
pub use keys::{ISSUER, shell_verifier};
pub use platform::{
    BASE, Change, MAX_BODY_BYTES, Platform, Refusal, Reply, SignedIn, Viewer, Write, base_defect,
    defects, display_name, events, health,
};

/// The README's example, compiled as a doc test.
#[cfg(doctest)]
#[doc = include_str!("../README.md")]
pub struct ReadmeExample;
