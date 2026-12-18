//! The keys of the shell, which sign its tokens.

use std::sync::Arc;

use hlin_identity::{JWKS_PATH, Jwks, JwksFetcher, Verifier};

/// The issuer that the tokens of a shell name, unless its operator chose
/// another.
pub const ISSUER: &str = "hlin";

/// A verifier that trusts the tokens of the shell at `shell` (for example
/// `http://127.0.0.1:8080`), with the issuer [`ISSUER`].
///
/// It fetches the keys from `{shell}/.well-known/hlin-keys.json` when it sees
/// a key it does not know, and keeps them for an hour. It fetches with
/// `curl`, so the platform needs no HTTP client of its own. Use
/// `Verifier::fetching` with a fetcher of your own to use another client.
pub fn shell_verifier(shell: &str) -> Arc<Verifier> {
    let url = keys_url(shell);
    Arc::new(Verifier::fetching(ISSUER, Box::new(Curl { url })))
}

fn keys_url(shell: &str) -> String {
    format!("{}/{JWKS_PATH}", shell.trim_end_matches('/'))
}

/// Fetches the key set with `curl`: blocking, because the verifier calls it
/// rarely and can wait.
struct Curl {
    url: String,
}

impl JwksFetcher for Curl {
    fn fetch(&self) -> Result<Jwks, String> {
        let output = std::process::Command::new("curl")
            .args(["-fsS", &self.url])
            .output()
            .map_err(|error| format!("could not run curl: {error}"))?;
        if !output.status.success() {
            return Err(format!("could not fetch {}", self.url));
        }
        serde_json::from_slice(&output.stdout).map_err(|error| error.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_keys_are_at_the_well_known_path_of_the_shell() {
        let at = "http://127.0.0.1:8080/.well-known/hlin-keys.json";
        assert_eq!(keys_url("http://127.0.0.1:8080"), at);
        assert_eq!(keys_url("http://127.0.0.1:8080/"), at);
    }

    #[test]
    fn a_shell_that_cannot_be_reached_is_an_error_not_a_panic() {
        // Port 9 (discard) on loopback: nothing answers.
        let fetcher = Curl {
            url: format!("http://127.0.0.1:9/{JWKS_PATH}"),
        };
        assert!(fetcher.fetch().is_err());
    }
}
