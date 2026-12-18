//! The files of a built module, served under the `assets` prefix of the
//! manifest (HLIN-A-0014).
//!
//! The shell fetches these files as itself, with no viewer identity, and
//! serves them to a sandboxed frame from its own origin. The code is the same
//! for each person, so this is only a file server. Who asks matters only to
//! the API.
//!
//! The rules:
//!
//! - **The files are in memory.** [`ModuleFiles::read`] reads a directory
//!   once, at start, or [`ModuleFiles::from_files`] takes files that the
//!   binary already holds. A file is found by its exact name, so no path that
//!   a caller sends ever reaches the filesystem.
//! - **Hashed names are `immutable`.** Trunk puts a content hash in the name
//!   of each file that it builds, except the entry document. So a new build
//!   is a new name. The entry and `boot.js` keep their names, so they are
//!   `no-cache`. The hash is a `u64` in hex *without leading zeros*, so one
//!   build in sixteen has a hash of fifteen digits.
//! - **Each file has an `ETag`**, from its content, and a matching
//!   `If-None-Match` gets `304`. The shell passes both through, so a
//!   `no-cache` file that the browser already has costs a round trip and not
//!   the file.

use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;

use axum::body::Bytes;
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use sha2::Digest;

/// The built module's files, by name.
#[derive(Debug, Clone, Default)]
pub struct ModuleFiles {
    files: Arc<HashMap<String, File>>,
}

#[derive(Debug)]
struct File {
    content_type: &'static str,
    immutable: bool,
    etag: HeaderValue,
    body: Bytes,
}

impl ModuleFiles {
    /// No module at all: every asset is 404, and the shell says the panel
    /// cannot be shown.
    pub fn none() -> Self {
        Self::default()
    }

    /// Each file directly in `dir`, which is how Trunk lays out a build.
    ///
    /// Subdirectories are not served. A name that starts with a dot is not
    /// served: a build tool can keep its own notes there.
    pub fn read(dir: &Path) -> std::io::Result<Self> {
        let mut files = Vec::new();
        for entry in std::fs::read_dir(dir)? {
            let entry = entry?;
            if !entry.file_type()?.is_file() {
                continue;
            }
            let Some(name) = entry.file_name().to_str().map(str::to_string) else {
                continue;
            };
            if name.starts_with('.') {
                continue;
            }
            files.push((name, std::fs::read(entry.path())?));
        }
        Ok(Self::from_files(files))
    }

    /// These files, by name. For a test, or anything that has them already.
    pub fn from_files(files: impl IntoIterator<Item = (String, Vec<u8>)>) -> Self {
        let files = files
            .into_iter()
            .map(|(name, body)| {
                let file = File {
                    content_type: content_type(&name),
                    immutable: is_hashed(&name),
                    etag: etag(&body),
                    body: Bytes::from(body),
                };
                (name, file)
            })
            .collect();
        Self {
            files: Arc::new(files),
        }
    }

    /// Whether there is an entry document to serve.
    pub fn has_entry(&self) -> bool {
        self.files.contains_key("index.html")
    }

    /// Whether there is a file of exactly this name.
    pub fn has(&self, name: &str) -> bool {
        self.files.contains_key(name)
    }

    /// One file's answer to a request with these headers: the file, `304`
    /// if the request already holds it, or 404.
    pub fn serve(&self, name: &str, asked: &HeaderMap) -> Response {
        let Some(file) = self.files.get(name) else {
            return StatusCode::NOT_FOUND.into_response();
        };
        let cache = if file.immutable {
            "public, max-age=31536000, immutable"
        } else {
            "no-cache"
        };
        let headers = [
            (
                header::CONTENT_TYPE,
                HeaderValue::from_static(file.content_type),
            ),
            (header::CACHE_CONTROL, HeaderValue::from_static(cache)),
            (header::ETAG, file.etag.clone()),
        ];
        if holds(asked, &file.etag) {
            return (StatusCode::NOT_MODIFIED, headers).into_response();
        }
        (headers, file.body.clone()).into_response()
    }
}

/// A strong validator for this content: the first 128 bits of its SHA-256.
fn etag(body: &[u8]) -> HeaderValue {
    let digest = sha2::Sha256::digest(body);
    let hex: String = digest[..16]
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    HeaderValue::from_str(&format!("\"{hex}\"")).expect("hex is a valid header value")
}

/// Whether `If-None-Match` names this validator, compared weakly as RFC 9110
/// says it must be, so a tag a cache or a compressing proxy marked `W/`
/// still matches.
fn holds(asked: &HeaderMap, etag: &HeaderValue) -> bool {
    let Some(tags) = asked
        .get(header::IF_NONE_MATCH)
        .and_then(|value| value.to_str().ok())
    else {
        return false;
    };
    let ours = etag.to_str().unwrap_or_default();
    tags.split(',')
        .map(str::trim)
        .any(|tag| tag == "*" || tag.strip_prefix("W/").unwrap_or(tag) == ours)
}

/// The type a file is served as. The shell insists on `application/wasm` and
/// `text/html` whatever is said here; the rest it takes from the platform.
fn content_type(name: &str) -> &'static str {
    match name.rsplit_once('.').map(|(_, extension)| extension) {
        Some("html") => "text/html; charset=utf-8",
        Some("js") => "text/javascript; charset=utf-8",
        Some("wasm") => "application/wasm",
        Some("css") => "text/css; charset=utf-8",
        _ => "application/octet-stream",
    }
}

/// Whether Trunk put a content hash in this name: `{crate}-{hash}.js`,
/// `{crate}-{hash}_bg.wasm`, `module-{hash}.css`.
///
/// The hash is a `u64` in hex with no leading zeros, so up to sixteen digits
/// and usually sixteen. Eight or more: fewer is one build in four billion,
/// and a short all-hex word at the end of a crate's name (`-beef`, `-cafe`)
/// must not pass for one.
fn is_hashed(name: &str) -> bool {
    let stem = name.split('.').next().unwrap_or(name);
    let stem = stem.strip_suffix("_bg").unwrap_or(stem);
    stem.rsplit_once('-').is_some_and(|(_, hash)| {
        (8..=16).contains(&hash.len()) && hash.bytes().all(|byte| byte.is_ascii_hexdigit())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn trunks_hashed_output_is_immutable_and_the_names_that_never_change_are_not() {
        assert!(is_hashed("tasks-module-ad726f0dc22e8941.js"));
        assert!(is_hashed("tasks-module-ad726f0dc22e8941_bg.wasm"));
        assert!(is_hashed("module-0123456789abcdef.css"));
        assert!(!is_hashed("index.html"));
        assert!(!is_hashed("boot.js"));
        assert!(!is_hashed("tasks-module.js"));
    }

    #[test]
    fn a_hash_trunk_wrote_without_its_leading_zero_is_still_a_hash() {
        // A real build: fifteen digits, because the hash began with a zero.
        // Served `no-cache` and with no validator, it was downloaded whole on
        // each visit (HLIN-T-0088).
        assert!(is_hashed("board-module-ef8fd81f1008991_bg.wasm"));
        assert!(is_hashed("board-module-ef8fd81f1008991.js"));
        assert!(!is_hashed("module-c9b6122.css"));
        assert!(!is_hashed("tasks-beef.js"));
        assert!(!is_hashed("tasks-cafe.js"));
    }

    #[test]
    fn a_second_visit_for_a_file_it_already_has_gets_304_and_no_body() {
        let files = ModuleFiles::from_files([
            ("index.html".to_string(), b"<!doctype html>".to_vec()),
            ("boot.js".to_string(), b"// boot".to_vec()),
            (
                "app-ad726f0dc22e8941_bg.wasm".to_string(),
                vec![0, 97, 115, 109],
            ),
        ]);
        for name in ["index.html", "boot.js", "app-ad726f0dc22e8941_bg.wasm"] {
            let first = files.serve(name, &HeaderMap::new());
            assert_eq!(first.status(), StatusCode::OK, "{name}");
            let etag = first.headers()[header::ETAG].clone();

            for sent in [
                etag.to_str().unwrap().to_string(),
                format!("W/{}", etag.to_str().unwrap()),
                format!("\"other\", {}", etag.to_str().unwrap()),
            ] {
                let mut asked = HeaderMap::new();
                asked.insert(header::IF_NONE_MATCH, HeaderValue::from_str(&sent).unwrap());
                let again = files.serve(name, &asked);
                assert_eq!(again.status(), StatusCode::NOT_MODIFIED, "{name}: {sent}");
                assert_eq!(again.headers()[header::ETAG], etag);
                assert!(again.headers().contains_key(header::CACHE_CONTROL));
            }
        }

        // A different file, or a changed one, is sent.
        let mut asked = HeaderMap::new();
        asked.insert(header::IF_NONE_MATCH, HeaderValue::from_static("\"stale\""));
        assert_eq!(files.serve("boot.js", &asked).status(), StatusCode::OK);
        let entry = files.serve("index.html", &HeaderMap::new());
        let boot = files.serve("boot.js", &HeaderMap::new());
        assert_ne!(entry.headers()[header::ETAG], boot.headers()[header::ETAG]);
    }

    #[test]
    fn a_file_is_served_with_its_type_and_its_caching() {
        let files = ModuleFiles::from_files([
            ("index.html".to_string(), b"<!doctype html>".to_vec()),
            (
                "app-ad726f0dc22e8941_bg.wasm".to_string(),
                vec![0, 97, 115, 109],
            ),
        ]);
        let entry = files.serve("index.html", &HeaderMap::new());
        assert_eq!(entry.status(), StatusCode::OK);
        assert_eq!(entry.headers()[header::CACHE_CONTROL], "no-cache");
        assert!(
            entry.headers()[header::CONTENT_TYPE]
                .to_str()
                .unwrap()
                .starts_with("text/html")
        );

        let wasm = files.serve("app-ad726f0dc22e8941_bg.wasm", &HeaderMap::new());
        assert_eq!(wasm.headers()[header::CONTENT_TYPE], "application/wasm");
        assert!(
            wasm.headers()[header::CACHE_CONTROL]
                .to_str()
                .unwrap()
                .contains("immutable")
        );
    }

    #[test]
    fn anything_not_in_the_build_is_not_found() {
        let files = ModuleFiles::from_files([("index.html".to_string(), vec![])]);
        for asked in ["../Cargo.toml", "missing.js", "", "index.html/"] {
            assert_eq!(
                files.serve(asked, &HeaderMap::new()).status(),
                StatusCode::NOT_FOUND,
                "{asked}"
            );
        }
        assert_eq!(
            ModuleFiles::none()
                .serve("index.html", &HeaderMap::new())
                .status(),
            StatusCode::NOT_FOUND
        );
    }

    #[test]
    fn a_build_is_read_from_its_directory_without_its_subdirectories_or_its_stamp() {
        let dir = std::env::temp_dir().join(format!("platform-module-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("nested")).unwrap();
        std::fs::write(dir.join("index.html"), "<!doctype html>").unwrap();
        std::fs::write(dir.join(".built-from"), "abc").unwrap();
        std::fs::write(dir.join("nested/ignored.js"), "").unwrap();

        let files = ModuleFiles::read(&dir).unwrap();
        std::fs::remove_dir_all(&dir).unwrap();

        assert!(files.has_entry());
        assert_eq!(
            files.serve("nested", &HeaderMap::new()).status(),
            StatusCode::NOT_FOUND
        );
        assert_eq!(
            files.serve(".built-from", &HeaderMap::new()).status(),
            StatusCode::NOT_FOUND
        );
    }
}
