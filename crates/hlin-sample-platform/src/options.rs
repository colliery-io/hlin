//! The choices of a `select` parameter, as `options.v1`.
//!
//! The one envelope left (HLIN-A-0017): the shell reads it to draw the
//! choices of `module-context`'s cluster select, and nothing else of this
//! platform's data.

use chrono::Utc;
use hlin_manifest::envelope::{Choice, Envelope, Options};

/// The clusters this platform's `select` offers, as `(value, label)`.
pub fn clusters(platform: &str) -> Vec<(String, String)> {
    vec![
        (format!("{platform}-us-east"), "US East".to_string()),
        (format!("{platform}-eu-west"), "EU West".to_string()),
        (format!("{platform}-lab"), "Lab".to_string()),
    ]
}

/// `options.v1`: what the cluster `select` offers.
pub fn cluster_options(platform: &str) -> Envelope {
    let options = clusters(platform)
        .into_iter()
        .map(|(value, label)| Choice {
            value,
            label,
            group: Some("Production".to_string()),
            extra: Default::default(),
        })
        .collect();

    Envelope::Options(Options {
        options,
        as_of: Some(Utc::now()),
        extra: Default::default(),
    })
}
