//! The reference platform, checked against the contracts it claims to follow.
//!
//! A sample platform that does not satisfy `hlin-manifest` would teach every
//! team that copies it to be wrong, so these tests are less about this binary
//! working and more about the reference being true.

use hlin_manifest::envelope::Envelope;
use hlin_manifest::{Class, classify_diff, parse_envelope, validate};
use hlin_sample_platform::{manifest, options};

use chrono::Utc;

const PLATFORM: &str = "orebank";

// -- The manifest is one the shell accepts --------------------------------

#[test]
fn the_reference_manifest_is_valid() {
    let document = manifest::build(PLATFORM, false);
    let checked = validate(&document, PLATFORM);

    assert!(
        checked.is_document_valid(),
        "document defect: {:?}",
        checked.document
    );
    assert!(
        checked.rejected().is_empty(),
        "a platform teams copy must have no rejected panels: {:?}",
        checked.rejected()
    );
    // A route prefix the shell cannot use refuses every request under it,
    // and says so only in a warning: `/api/module/annotations` without its
    // trailing `/` did exactly that to the annotations module's writes.
    assert!(
        checked.unusable_routes.is_empty(),
        "every declared route prefix is usable: {:?}",
        checked.unusable_routes
    );
    // Every panel declared, accepted. Counted from the document rather than
    // written down, because a number here asserts nothing about validation
    // beyond how many panels this platform happened to have on the day it was
    // written — and fails the moment one is added, which is not a defect.
    assert_eq!(
        checked.accepted_keys().len(),
        document.panels.len(),
        "a platform team's copy must have every panel accepted"
    );
}

#[test]
fn the_manifest_round_trips_through_the_contract_crate() {
    let document = manifest::build(PLATFORM, false);
    let json = serde_json::to_string(&document).expect("serialises");
    let parsed = hlin_manifest::parse_str(&json).expect("parses");
    assert_eq!(document, parsed);
}

#[test]
fn every_panel_and_page_is_drawn_by_a_module() {
    // The shell draws no platform data (HLIN-A-0017), so the reference
    // declares none: each panel and each page names a module, and nothing else.
    let document = manifest::build(PLATFORM, false);

    for panel in &document.panels {
        assert!(panel.ui.is_some(), "`{}` names a module", panel.key);
        assert!(panel.data.is_none(), "`{}` declares no data", panel.key);
        assert!(panel.kind.is_none(), "`{}` declares no kind", panel.key);
        assert!(
            panel.envelope.is_none(),
            "`{}` declares no envelope",
            panel.key
        );
        assert!(
            panel.component.is_none(),
            "`{}` asks for no component",
            panel.key
        );
    }
    for page in &document.navigation {
        assert!(page.ui.is_some(), "page `{}` names a module", page.path);
    }
}

#[test]
fn the_contract_is_a_new_major_for_the_panels_it_removed() {
    let document = manifest::build(PLATFORM, false);
    assert_eq!(
        document.contract_version.major, 3,
        "removing panels is breaking (HLIN-A-0002)"
    );
}

#[test]
fn a_select_panel_names_an_options_endpoint() {
    let document = manifest::build(PLATFORM, false);
    let panel = document.panel("module-context").expect("panel exists");

    let select = panel
        .params
        .iter()
        .find(|declaration| declaration.param == "select")
        .expect("declares a select");

    assert_eq!(
        select.config.get("options").and_then(|v| v.as_str()),
        Some("api/hlin/orebank-clusters")
    );
}

// -- The breaking manifest is breaking ------------------------------------

#[test]
fn the_breaking_manifest_is_a_violation_the_shell_can_catch() {
    let before = manifest::build(PLATFORM, false);
    let after = manifest::build(PLATFORM, true);

    assert!(
        before.panel(manifest::BREAKING_PANEL_KEY).is_some()
            && after.panel(manifest::BREAKING_PANEL_KEY).is_none(),
        "the breaking manifest drops `{}`",
        manifest::BREAKING_PANEL_KEY
    );
    assert!(
        before
            .panel(manifest::BREAKING_PANEL_KEY)
            .is_some_and(|panel| panel.ui.is_some()),
        "the dropped panel is a module panel"
    );

    let report = classify_diff(&before, &after);
    assert_eq!(report.class, Class::Breaking);
    assert!(
        matches!(report.verdict, hlin_manifest::Verdict::Violation { .. }),
        "the version is unchanged, so this must read as a violation: {:?}",
        report.verdict
    );

    // And it is still a valid document, so the shell sees a contract change
    // rather than a malformed platform.
    let checked = validate(&after, PLATFORM);
    assert!(checked.is_document_valid());
    assert!(checked.rejected().is_empty());
}

// -- The one envelope left: the choices of a select ------------------------

#[test]
fn the_options_endpoint_returns_options_v1() {
    let json = serde_json::to_vec(&options::cluster_options(PLATFORM)).expect("serialises");
    parse_envelope(&json, "options.v1")
        .unwrap_or_else(|defect| panic!("options.v1 should be accepted: {defect}"));
}

#[test]
fn the_options_endpoint_offers_what_the_select_accepts() {
    let Envelope::Options(offered) = options::cluster_options(PLATFORM) else {
        panic!("expected options")
    };
    let offered: Vec<&str> = offered
        .options
        .iter()
        .map(|choice| choice.value.as_str())
        .collect();

    for (value, _) in options::clusters(PLATFORM) {
        assert!(offered.contains(&value.as_str()));
    }
}

// -- Identity, end to end -------------------------------------------------

#[test]
fn a_platform_in_token_mode_accepts_only_tokens_meant_for_it() {
    // The two crates meeting: the shell mints, the platform verifies. This is
    // the check every real platform will perform, so the reference must show
    // it working and show it refusing.
    use hlin_identity::{Issuer, Principal, Verifier};

    let shell = Issuer::generate("hlin");
    let verifier = Verifier::with_keys("hlin", shell.jwks());
    let person = Principal::new("u_dev").with_groups(["oncall"]);

    let for_us = shell.mint(&person, PLATFORM).expect("mints");
    let claims = verifier.verify(&for_us, PLATFORM).expect("accepted");
    assert_eq!(claims.sub, "u_dev");
    assert!(
        claims.in_group("oncall"),
        "groups reach the platform intact"
    );

    let for_someone_else = shell.mint(&person, "stampmill").expect("mints");
    assert!(
        verifier.verify(&for_someone_else, PLATFORM).is_err(),
        "a token for another platform must not open this one"
    );
}

// -- The event stream (HLIN-S-0006) ---------------------------------------

/// This platform, on a real port.
///
/// A real socket rather than `oneshot`, because what is under test is a
/// response that never ends: an in-process call would return the stream's first
/// chunk and prove nothing about holding it open.
async fn serving() -> (
    String,
    std::sync::Arc<hlin_sample_platform::changes::Changes>,
) {
    let changes = hlin_sample_platform::changes::Changes::new();
    let config = hlin_sample_platform::Config {
        name: PLATFORM.to_string(),
        breaking: false,
        identity: hlin_sample_platform::IdentityMode::Open,
        changes: changes.clone(),
        annotations: std::sync::Arc::new(hlin_sample_platform::annotations::Annotations::new()),
        built: hlin_sample_platform::built::Built::none(),
    };

    let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0))
        .await
        .unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(async move {
        axum::serve(listener, hlin_sample_platform::router(config))
            .await
            .unwrap();
    });

    (base, changes)
}

/// Read from a held-open response until `looking_for` appears, or give up.
async fn watch_for(
    response: reqwest::Response,
    looking_for: &str,
    patience: std::time::Duration,
) -> Option<String> {
    use futures::StreamExt;

    let mut body = response.bytes_stream();
    let mut seen = String::new();

    let deadline = tokio::time::Instant::now() + patience;
    while tokio::time::Instant::now() < deadline {
        let next = tokio::time::timeout_at(deadline, body.next()).await;
        match next {
            Ok(Some(Ok(chunk))) => {
                seen.push_str(&String::from_utf8_lossy(&chunk));
                if seen.contains(looking_for) {
                    return Some(seen);
                }
            }
            Ok(Some(Err(_))) | Ok(None) => return None,
            Err(_) => return None,
        }
    }
    None
}

#[tokio::test]
async fn the_manifest_says_where_its_events_are() {
    let document = manifest::build(PLATFORM, false);
    assert_eq!(document.events.as_deref(), Some("api/events"));

    for panel in hlin_sample_platform::changes::REPORTED {
        assert!(
            document.panel(panel).is_some(),
            "the stream announces only panels this platform offers, and `{panel}` is not one"
        );
    }
}

#[tokio::test]
async fn a_change_reaches_a_subscriber_as_an_event() {
    let (base, changes) = serving().await;

    let stream = reqwest::Client::new()
        .get(format!("{base}/api/events"))
        .send()
        .await
        .expect("the stream opens");

    assert_eq!(stream.status(), 200);
    assert_eq!(
        stream
            .headers()
            .get("content-type")
            .and_then(|value| value.to_str().ok()),
        Some("text/event-stream"),
        "an SSE endpoint that does not say so is one no client will treat as one"
    );

    // Given after the subscription exists, which is the order a shell relies on.
    changes.announce(hlin_sample_platform::changes::ANNOTATIONS);

    let seen = watch_for(stream, "changed", std::time::Duration::from_secs(5))
        .await
        .expect("the change was announced");

    assert!(seen.contains("event: changed"), "{seen}");
    assert!(seen.contains(r#""panel":"annotations""#), "{seen}");
}

#[tokio::test]
async fn a_pinned_note_is_announced_after_it_is_stored() {
    // The race a platform has to get right: a module that reads again the
    // instant it is told must read the new note, not the old list.
    let (base, _changes) = serving().await;
    use hlin_sample_platform::annotations::{PATH, PIN};

    let stream = reqwest::Client::new()
        .get(format!("{base}/api/events"))
        .send()
        .await
        .unwrap();

    let pinned = reqwest::Client::new()
        .post(format!("{base}{PIN}"))
        .header("Idempotency-Key", "k-announce")
        .body(r#"{"text":"deployed 4.2"}"#)
        .send()
        .await
        .unwrap();
    assert_eq!(pinned.status(), 201);

    let seen = watch_for(stream, "changed", std::time::Duration::from_secs(5))
        .await
        .expect("the pin was announced");
    assert!(seen.contains(r#""panel":"annotations""#), "{seen}");
    assert!(
        !seen.contains("deployed"),
        "an event carries news, not data: {seen}"
    );

    let read: serde_json::Value = reqwest::get(format!("{base}{PATH}"))
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(
        read["annotations"].as_array().map(Vec::len),
        Some(1),
        "the write lands before the announcement: {read}"
    );
}

#[tokio::test]
async fn many_shells_may_watch_one_platform() {
    // A shell reconnects, and a test suite subscribes repeatedly. Subscribers
    // must not interfere with one another.
    let (base, changes) = serving().await;

    let mut streams = Vec::new();
    for _ in 0..4 {
        streams.push(
            reqwest::Client::new()
                .get(format!("{base}/api/events"))
                .send()
                .await
                .unwrap(),
        );
    }

    changes.announce(hlin_sample_platform::changes::ANNOTATIONS);

    for stream in streams {
        assert!(
            watch_for(stream, "changed", std::time::Duration::from_secs(5))
                .await
                .is_some(),
            "every subscriber hears about it"
        );
    }
}

#[tokio::test]
async fn a_quiet_platform_still_says_it_is_there() {
    // The heartbeat, and the reason it is required rather than encouraged: a
    // connection can stop delivering without closing, and without this there is
    // nothing on the wire to tell a healthy silent stream from a dead one.
    let (base, _changes) = serving().await;

    let stream = reqwest::Client::new()
        .get(format!("{base}/api/events"))
        .send()
        .await
        .unwrap();

    // Nothing is changed here on purpose. The only thing that can arrive is the
    // keep-alive.
    let seen = watch_for(stream, ":", std::time::Duration::from_secs(25))
        .await
        .expect("a stream with nothing to say still says something");

    assert!(
        seen.trim_start().starts_with(':'),
        "a heartbeat is an SSE comment, which a client ignores as data and reads \
         as liveness: {seen:?}"
    );
}

// -- The feed its module streams -------------------------------------------

async fn feed_counts(base: &str, id: &str) -> serde_json::Value {
    reqwest::get(format!("{base}/api/module/feed/{id}"))
        .await
        .unwrap()
        .json()
        .await
        .unwrap()
}

#[tokio::test]
async fn the_feed_ticks_in_order_and_counts_what_it_wrote_until_its_reader_leaves() {
    use futures::StreamExt;
    let (base, _changes) = serving().await;

    let feed = reqwest::get(format!("{base}/api/module/feed?id=counted&every_ms=10"))
        .await
        .expect("the feed opens");
    assert_eq!(
        feed.headers()
            .get("content-type")
            .and_then(|value| value.to_str().ok()),
        Some("text/event-stream")
    );

    let mut body = feed.bytes_stream();
    let mut read = String::new();
    while !read.contains("data: tick 3\n") {
        let piece = body.next().await.expect("more").expect("a piece");
        read.push_str(&String::from_utf8_lossy(&piece));
    }
    let order: Vec<usize> = (0..4)
        .map(|n| read.find(&format!("data: tick {n}\n")).expect("each tick"))
        .collect();
    assert!(order.windows(2).all(|pair| pair[0] < pair[1]), "{read}");

    let open = feed_counts(&base, "counted").await;
    assert_eq!(open["open"], true);
    assert!(open["ticks"].as_u64().unwrap() >= 4);

    drop(body);
    let mut closed = false;
    for _ in 0..100 {
        if feed_counts(&base, "counted").await["open"] == false {
            closed = true;
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }
    assert!(closed, "the feed saw its reader leave");

    let unknown = reqwest::get(format!("{base}/api/module/feed/never-opened"))
        .await
        .unwrap();
    assert_eq!(unknown.status(), 404);
}

// -- The annotations module's API (HLIN-T-0071) ----------------------------

/// A write through the shell is the viewer's, and only for the one request
/// its token was minted for: a read's token, or one bound to another path, is
/// refused, and the same idempotency key is the same note.
#[tokio::test]
async fn a_note_is_pinned_as_the_viewer_once_and_only_with_a_token_bound_to_it() {
    use hlin_identity::{BoundRequest, IDENTITY_HEADER, Issuer, Principal, Verifier};
    use hlin_sample_platform::annotations::{PATH, PIN};

    let shell = Issuer::generate("hlin");
    let config = hlin_sample_platform::Config {
        name: PLATFORM.to_string(),
        breaking: false,
        identity: hlin_sample_platform::IdentityMode::Token {
            verifier: std::sync::Arc::new(Verifier::with_keys("hlin", shell.jwks())),
        },
        changes: hlin_sample_platform::changes::Changes::new(),
        annotations: std::sync::Arc::new(hlin_sample_platform::annotations::Annotations::new()),
        built: hlin_sample_platform::built::Built::none(),
    };
    let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0))
        .await
        .unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(async move {
        axum::serve(listener, hlin_sample_platform::router(config))
            .await
            .unwrap();
    });

    let ada = Principal::new("u_ada").with_name("Ada");
    let bound = |path: &str| {
        shell
            .mint_bound(
                &ada,
                PLATFORM,
                &BoundRequest::new("POST", path).expect("a plain path"),
            )
            .expect("mints")
    };
    let client = reqwest::Client::new();
    let pin = |token: String, key: Option<&str>| {
        let mut request = client
            .post(format!("{base}{PIN}"))
            .header(IDENTITY_HEADER, token)
            .body(r#"{"text":"deployed 4.2"}"#);
        if let Some(key) = key {
            request = request.header("Idempotency-Key", key);
        }
        request.send()
    };

    let read_token = shell.mint(&ada, PLATFORM).expect("mints");
    assert_eq!(pin(read_token, Some("k-1")).await.unwrap().status(), 401);
    let elsewhere = bound("/api/module/whoami");
    assert_eq!(pin(elsewhere, Some("k-1")).await.unwrap().status(), 401);
    assert_eq!(pin(bound(PIN), None).await.unwrap().status(), 400);

    let first = pin(bound(PIN), Some("k-1")).await.unwrap();
    assert_eq!(first.status(), 201);
    let first: serde_json::Value = first.json().await.unwrap();
    assert_eq!(first["author"], "Ada");
    let again = pin(bound(PIN), Some("k-1")).await.unwrap();
    assert_eq!(again.status(), 200, "the same key is the same write");
    let again: serde_json::Value = again.json().await.unwrap();
    assert_eq!(again["id"], first["id"]);

    let now = Utc::now().timestamp_millis();
    let read = client
        .get(format!("{base}{PATH}?from={}&to={}", now - 60_000, now + 1))
        .header(IDENTITY_HEADER, shell.mint(&ada, PLATFORM).unwrap())
        .send()
        .await
        .unwrap();
    assert_eq!(read.status(), 200);
    let read: serde_json::Value = read.json().await.unwrap();
    assert_eq!(read["viewer"], "Ada");
    assert_eq!(read["annotations"].as_array().unwrap().len(), 1);

    let before = client
        .get(format!("{base}{PATH}?to={}", now - 60_000))
        .header(IDENTITY_HEADER, shell.mint(&ada, PLATFORM).unwrap())
        .send()
        .await
        .unwrap();
    let before: serde_json::Value = before.json().await.unwrap();
    assert!(before["annotations"].as_array().unwrap().is_empty());
}
