//! A reference platform, from Hlin's side of the boundary.
//!
//! This is what a platform looks like to the shell: a manifest at a well-known
//! path, modules that draw its panels and pages, the routes those modules read
//! and write through the shell, an event stream, and a health check. The shell
//! draws none of its data (HLIN-A-0017). It exists to be copied. Everything in
//! it is deliberately ordinary, because it is documentation as much as it is
//! code, and a platform team reading it should find nothing clever to work
//! around.
//!
//! It can be started in either identity mode from [[HLIN-S-0005]], so a demo
//! can show a platform that needed no change beside one that verifies a token.

pub mod annotations;
pub mod built;
pub mod changes;
pub mod feed;
pub mod manifest;
pub mod modules;
pub mod options;
pub mod routes;

pub use routes::{Config, IdentityMode, router};
