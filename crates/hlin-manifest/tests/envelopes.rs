//! The one envelope left, `options.v1`, as tests.
//!
//! The data envelopes are retired (decision HLIN-A-0017). A document that names
//! one is unknown, as any other name the shell does not know.

use hlin_manifest::envelope::{Envelope, MAX_DOCUMENT_BYTES};
use hlin_manifest::envelope_validate::MAX_OPTIONS;
use hlin_manifest::{EnvelopeDefect, parse_envelope};

const OPTIONS: &str = r#"{
  "envelope": "options.v1",
  "options": [
    { "value": "us-east", "label": "US East", "group": "Production" },
    { "value": "eu-west", "label": "EU West", "group": "Production" },
    { "value": "lab",     "label": "Lab" }
  ]
}"#;

fn accept(document: &str) -> Envelope {
    parse_envelope(document.as_bytes(), "options.v1")
        .unwrap_or_else(|defect| panic!("options.v1 should be accepted: {defect}"))
}

fn reject(document: &str, promised: &str) -> EnvelopeDefect {
    parse_envelope(document.as_bytes(), promised).expect_err("should be rejected")
}

#[test]
fn the_example_round_trips_and_carries_its_values() {
    let Envelope::Options(options) = accept(OPTIONS);
    assert_eq!(options.options.len(), 3);
    assert_eq!(options.options[0].group.as_deref(), Some("Production"));
    assert_eq!(options.options[2].group, None);

    let written = serde_json::to_value(Envelope::Options(options.clone())).unwrap();
    assert_eq!(written["envelope"], "options.v1");
    assert_eq!(accept(&written.to_string()), Envelope::Options(options));
}

#[test]
fn unknown_fields_are_preserved() {
    let document = r#"{ "envelope": "options.v1", "options": [], "cursor": "next" }"#;
    let Envelope::Options(options) = accept(document);
    assert!(options.extra.contains_key("cursor"));
    assert!(serde_json::to_string(&options).unwrap().contains("cursor"));
}

#[test]
fn as_of_is_readable() {
    assert!(accept(OPTIONS).as_of().is_none());
    let dated = r#"{ "envelope": "options.v1", "options": [], "as_of": "2026-09-07T11:30:00Z" }"#;
    assert!(accept(dated).as_of().is_some());
}

#[test]
fn a_document_must_declare_what_it_is() {
    let anonymous = r#"{ "options": [] }"#;
    assert!(matches!(
        reject(anonymous, "options.v1"),
        EnvelopeDefect::Unreadable { .. }
    ));
}

#[test]
fn a_retired_envelope_is_unknown_from_either_side() {
    for retired in ["scalar.v1", "series.v1", "records.v1", "status.v1"] {
        let document = format!(r#"{{ "envelope": "{retired}", "value": 1 }}"#);
        assert_eq!(
            reject(&document, "options.v1"),
            EnvelopeDefect::UnknownEnvelope {
                declared: retired.to_string()
            },
            "a document naming {retired}"
        );
        assert_eq!(
            reject(OPTIONS, retired),
            EnvelopeDefect::UnknownEnvelope {
                declared: retired.to_string()
            },
            "a caller expecting {retired}"
        );
    }
}

#[test]
fn a_document_over_the_size_limit_is_rejected_rather_than_truncated() {
    let padding = "x".repeat(MAX_DOCUMENT_BYTES);
    let oversized =
        format!(r#"{{ "envelope": "options.v1", "options": [], "note": "{padding}" }}"#);
    assert!(matches!(
        reject(&oversized, "options.v1"),
        EnvelopeDefect::TooLarge { .. }
    ));
}

#[test]
fn too_many_options_is_rejected() {
    let choices: Vec<String> = (0..=MAX_OPTIONS)
        .map(|index| format!(r#"{{ "value": "v{index}", "label": "L{index}" }}"#))
        .collect();
    let document = format!(
        r#"{{ "envelope": "options.v1", "options": [{}] }}"#,
        choices.join(",")
    );
    assert_eq!(
        reject(&document, "options.v1"),
        EnvelopeDefect::OverLimit {
            collection: "options",
            count: MAX_OPTIONS + 1,
            limit: MAX_OPTIONS,
        }
    );
}

#[test]
fn no_options_is_an_answer_rather_than_a_failure() {
    let Envelope::Options(options) = accept(r#"{ "envelope": "options.v1", "options": [] }"#);
    assert!(options.options.is_empty());
}

#[test]
fn two_options_may_not_share_a_value() {
    let document = r#"{ "envelope": "options.v1",
        "options": [{ "value": "a", "label": "A" }, { "value": "a", "label": "Also A" }] }"#;
    assert_eq!(
        reject(document, "options.v1"),
        EnvelopeDefect::Duplicate {
            collection: "option",
            name: "a".to_string(),
        }
    );
}
