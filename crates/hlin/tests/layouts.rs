//! Composition, over the shell's own HTTP surface.
//!
//! The layout API is the whole write path for the thing the product exists to
//! let people do, so these drive the real router rather than the handlers:
//! routing, extraction, status codes and ownership are all part of the
//! behaviour being claimed.
//!
//! Everything runs against a fake manifest client and the in-memory store, so
//! there is no network and no database.

use std::sync::Arc;

use async_trait::async_trait;
use axum::body::Body;
use axum::http::{Request, StatusCode};
use hlin::config::{AuthConfig, Config, PlatformConfig, Timings};
use hlin::identity::CredentialConfig;
use hlin::manifest_client::{Fetched, ManifestClient};
use hlin::registry::Registry;
use hlin::server::{AppState, router};
use hlin::store::{MemoryStore, Store};
use hlin_manifest::Manifest;
use hlin_stream::layout::{
    CatalogPlatform, LayoutDocument, LayoutSummary, PanelInstanceDocument, Placement,
};
use tower::ServiceExt;

/// Panels as items.
fn items(panels: Vec<PanelInstanceDocument>) -> Vec<hlin_stream::layout::LayoutItem> {
    panels.into_iter().map(Into::into).collect()
}

/// The panels on a layout, in order.
fn panels(layout: &LayoutDocument) -> Vec<PanelInstanceDocument> {
    layout.panels().cloned().collect()
}

const PLATFORM: &str = "orebank";
const OTHER: &str = "smelter";

/// A client that answers every platform with the same manifest, with its id
/// rewritten so two configured platforms look like two platforms.
struct Everywhere;

#[async_trait]
impl ManifestClient for Everywhere {
    async fn fetch(&self, base_url: &str) -> Fetched {
        let id = if base_url.ends_with("9998") {
            OTHER
        } else {
            PLATFORM
        };
        Fetched::Document(Box::new(manifest(id)))
    }
}

/// Both platforms offer the same two shell-drawn panels. The second also ships
/// modules: one panel drawn only by its module, so there is a panel on offer
/// the shell has nothing to fetch for.
fn manifest(id: &str) -> Manifest {
    let modules = if id == OTHER {
        r#""assets": "/ui/",
          "routes": { "read": ["/api/"] },"#
    } else {
        ""
    };
    let board = if id == OTHER {
        r#",
            { "key": "board", "title": "Board",
               "ui": { "entry": "/ui/board/index.html", "bridge": 1 } }"#
    } else {
        ""
    };
    // Three navigation entries: a plain link, a page the shell hosts, and a
    // page whose module is outside the platform's assets and so cannot be.
    let navigation = if id == OTHER {
        r#""navigation": [
            { "label": "Overview", "path": "overview" },
            { "label": "Lists", "path": "lists", "weight": 5,
              "ui": { "entry": "/ui/lists/index.html", "bridge": 1 } },
            { "label": "Elsewhere", "path": "elsewhere",
              "ui": { "entry": "/elsewhere/index.html", "bridge": 1 } }
          ],"#
    } else {
        ""
    };
    hlin_manifest::parse_str(&format!(
        r#"{{
          "schema_version": 1,
          "contract_version": "1.0.0",
          "platform": {{ "id": "{id}", "name": "{id}" }},
          {modules}
          {navigation}
          "panels": [
            {{ "key": "throughput", "title": "Throughput", "kind": "timeseries",
               "envelope": "series.v1", "data": "api/throughput" }},
            {{ "key": "queue-depth", "title": "Queue depth", "kind": "stat",
               "envelope": "scalar.v1", "data": "api/queue-depth" }}{board}
          ],
          "health": "api/health"
        }}"#
    ))
    .expect("fixture parses")
}

fn config() -> Config {
    Config {
        public_url: None,
        modules: Default::default(),
        compression: Default::default(),
        bind: "127.0.0.1".to_string(),
        port: 8080,
        issuer: "hlin".to_string(),
        key_path: "/tmp/unused.key".into(),
        ca_bundle: None,
        default_surface: None,
        brand: Default::default(),
        database_url: None,
        database_url_env: None,
        admin: Default::default(),
        frontend: "unused".into(),
        auth: AuthConfig::default(),
        timings: Timings {
            poll_seconds: 30,
            debounce_observations: 2,
            upstream_timeout_seconds: 10,
            ..Default::default()
        },
        platforms: vec![
            PlatformConfig {
                modules: Default::default(),
                id: PLATFORM.to_string(),
                base_url: "http://127.0.0.1:9999".to_string(),
                auth: CredentialConfig::HlinToken,
            },
            PlatformConfig {
                modules: Default::default(),
                id: OTHER.to_string(),
                base_url: "http://127.0.0.1:9998".to_string(),
                auth: CredentialConfig::HlinToken,
            },
        ],
    }
}

/// A shell with both platforms already discovered.
async fn shell() -> (axum::Router, Arc<dyn Store>, Arc<Config>) {
    shell_with(config()).await
}

/// The same shell, with an authenticator of the caller's choosing.
async fn shell_with(configured: Config) -> (axum::Router, Arc<dyn Store>, Arc<Config>) {
    let config = Arc::new(configured);
    let issuer = Arc::new(hlin_identity::Issuer::generate("hlin"));
    let store: Arc<dyn Store> = Arc::new(MemoryStore::new());
    let registry = Arc::new(
        Registry::new(&config, issuer.clone(), store.clone(), Arc::new(Everywhere))
            .expect("registry builds"),
    );

    registry.poll_all().await;

    let state = AppState {
        config: config.clone(),
        registry,
        issuer,
        surfaces: Arc::new(hlin::surfaces::Surfaces::new()),
        store: store.clone(),
        client: reqwest::Client::new(),
        stream_client: reqwest::Client::new(),
        proxy_client: hlin::clients::Clients::plain().proxying,
        compressed: Default::default(),
        streams: Arc::new(hlin::stream::streams::Streams::new()),
    };

    (router(state), store, config)
}

async fn call(app: &axum::Router, request: Request<Body>) -> (StatusCode, serde_json::Value) {
    let response = app
        .clone()
        .oneshot(request)
        .await
        .expect("the router answers");
    let status = response.status();
    let bytes = axum::body::to_bytes(response.into_body(), 1 << 20)
        .await
        .expect("a readable body");
    let body = serde_json::from_slice(&bytes).unwrap_or(serde_json::Value::Null);
    (status, body)
}

fn get(path: &str) -> Request<Body> {
    Request::builder()
        .uri(path)
        .body(Body::empty())
        .expect("a request")
}

fn send(method: &str, path: &str, body: &serde_json::Value) -> Request<Body> {
    Request::builder()
        .method(method)
        .uri(path)
        .header("content-type", "application/json")
        .body(Body::from(body.to_string()))
        .expect("a request")
}

// -- The catalogue --------------------------------------------------------

#[tokio::test]
async fn the_picker_is_offered_every_accepted_panel_grouped_by_platform() {
    let (app, _, _) = shell().await;

    let (status, body) = call(&app, get("/api/panels")).await;
    assert_eq!(status, StatusCode::OK);

    let platforms: Vec<CatalogPlatform> = serde_json::from_value(body).expect("a catalogue");
    assert_eq!(platforms.len(), 2, "both configured platforms are listed");

    let orebank = platforms
        .iter()
        .find(|platform| platform.id == PLATFORM)
        .expect("the platform is in the catalogue");
    assert_eq!(orebank.panels.len(), 2);

    let throughput = orebank
        .panels
        .iter()
        .find(|panel| panel.key == "throughput")
        .expect("the panel is offered");

    assert_eq!(throughput.reference, "orebank/throughput");
    assert_eq!(throughput.envelope.as_deref(), Some("series.v1"));
    assert_eq!(
        throughput.ui, None,
        "a panel with no module says so rather than naming an entry"
    );
    assert!(
        throughput.available_kinds.is_empty(),
        "the page offers no choice of kind: it draws no data (HLIN-A-0017)"
    );
}

#[tokio::test]
async fn navigation_is_listed_with_a_module_only_where_the_shell_can_host_it() {
    let (app, _, _) = shell().await;

    let (_, body) = call(&app, get("/api/panels")).await;
    let platforms: Vec<CatalogPlatform> = serde_json::from_value(body).expect("a catalogue");
    let smelter = platforms
        .iter()
        .find(|platform| platform.id == OTHER)
        .expect("the platform is in the catalogue");

    let listed: Vec<(&str, Option<&str>)> = smelter
        .navigation
        .iter()
        .map(|entry| {
            (
                entry.path.as_str(),
                entry.ui.as_ref().map(|ui| ui.entry.as_str()),
            )
        })
        .collect();
    assert_eq!(
        listed,
        vec![
            ("overview", None),
            ("lists", Some("/ui/lists/index.html")),
            // Rejected: the entry stays, as the link it degrades to, and the
            // page does not.
            ("elsewhere", None),
        ]
    );
    assert_eq!(smelter.navigation[1].label, "Lists");
    assert_eq!(smelter.navigation[1].weight, 5);

    let orebank = platforms
        .iter()
        .find(|platform| platform.id == PLATFORM)
        .expect("the platform is in the catalogue");
    assert!(
        orebank.navigation.is_empty(),
        "a platform with no navigation lists none"
    );
}

#[tokio::test]
async fn a_panel_drawn_only_by_its_module_is_offered_with_where_to_mount_it() {
    let (app, _, _) = shell().await;

    let (_, body) = call(&app, get("/api/panels")).await;
    let platforms: Vec<CatalogPlatform> = serde_json::from_value(body).expect("a catalogue");
    let smelter = platforms
        .iter()
        .find(|platform| platform.id == OTHER)
        .expect("the platform is in the catalogue");

    let board = smelter
        .panels
        .iter()
        .find(|panel| panel.key == "board")
        .expect("a module-only panel can be put on a surface, so it is offered");
    let ui = board.ui.as_ref().expect("and says which module draws it");
    assert_eq!(ui.entry, "/ui/board/index.html");
    assert_eq!(ui.bridge, 1);
    assert_eq!(
        (board.kind.as_deref(), board.envelope.as_deref()),
        (None, None),
        "the shell has nothing to draw it with, and does not pretend otherwise"
    );
    assert!(board.available_kinds.is_empty());

    // The page enforces a frame's limits itself, so it is told them, and only
    // for a platform that ships modules at all.
    let limits = smelter
        .module_limits
        .expect("a platform with assets carries its limits");
    assert_eq!(limits.fetches_in_flight, 8);
    assert_eq!(limits.messages_per_second, 50);
    let orebank = platforms
        .iter()
        .find(|platform| platform.id == PLATFORM)
        .expect("the platform is in the catalogue");
    assert_eq!(orebank.module_limits, None);
}

#[tokio::test]
async fn a_surface_follows_the_platforms_of_its_module_panels_and_fetches_nothing() {
    // The shell draws no data (HLIN-A-0017): a surface holds no panel, only
    // the platforms whose modules are on its layout, so it can pass their
    // `changed` on. A panel its platform offers with no module brings
    // nothing to follow.
    let config = Arc::new(config());
    let issuer = Arc::new(hlin_identity::Issuer::generate("hlin"));
    let store: Arc<dyn Store> = Arc::new(MemoryStore::new());
    let registry = Arc::new(
        Registry::new(&config, issuer.clone(), store.clone(), Arc::new(Everywhere))
            .expect("registry builds"),
    );
    registry.poll_all().await;

    let surfaces = Arc::new(hlin::surfaces::Surfaces::new());
    let state = AppState {
        config: config.clone(),
        registry,
        issuer,
        surfaces: surfaces.clone(),
        store: store.clone(),
        client: reqwest::Client::new(),
        stream_client: reqwest::Client::new(),
        proxy_client: hlin::clients::Clients::plain().proxying,
        compressed: Default::default(),
        streams: Arc::new(hlin::stream::streams::Streams::new()),
    };
    let app = router(state.clone());

    let (_, home) = call(&app, get("/api/layouts/home")).await;
    let mut layout: LayoutDocument = serde_json::from_value(home).expect("a layout");
    let id = layout.id.clone().expect("an identity");
    layout.items = items(vec![
        PanelInstanceDocument::new(OTHER, "board", Placement::default()),
        PanelInstanceDocument::new(
            PLATFORM,
            "throughput",
            Placement {
                x: 6,
                ..Placement::default()
            },
        ),
    ]);
    let (status, body) = call(
        &app,
        send(
            "PUT",
            &format!("/api/layouts/{id}"),
            &serde_json::to_value(&layout).expect("serialises"),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "a module panel can be placed");
    let written: LayoutDocument = serde_json::from_value(body).expect("a layout");
    assert_eq!(panels(&written).len(), 2);

    let headers = axum::http::HeaderMap::new();
    let principal = config
        .principal_from(&headers)
        .known()
        .expect("the dev authenticator always answers");
    let running = surfaces
        .for_surface(&id, &principal, &state)
        .await
        .expect("a surface");

    assert!(running.shows(OTHER), "the module's platform is followed");
    assert!(
        !running.shows(PLATFORM),
        "a panel with no module brings nothing to follow"
    );
}

// -- Layouts --------------------------------------------------------------

#[tokio::test]
async fn a_first_visit_lands_on_a_layout_that_did_not_exist_yet() {
    let (app, _, _) = shell().await;

    let (status, body) = call(&app, get("/api/layouts/home")).await;
    assert_eq!(status, StatusCode::OK);

    let layout: LayoutDocument = serde_json::from_value(body).expect("a layout");
    assert!(layout.id.is_some(), "it was stored, so it has an identity");
    assert!(panels(&layout).is_empty(), "and nothing on it yet");
    assert!(layout.editable, "the principal who got it owns it");

    // Asking again returns the same one rather than making a second.
    let (_, again) = call(&app, get("/api/layouts/home")).await;
    let again: LayoutDocument = serde_json::from_value(again).expect("a layout");
    assert_eq!(again.id, layout.id, "a second visit is not a second layout");

    let (_, listed) = call(&app, get("/api/layouts")).await;
    let listed: Vec<LayoutSummary> = serde_json::from_value(listed).expect("a list");
    assert_eq!(listed.len(), 1);
}

/// A surface has one time range, kept in its layout (HLIN-A-0017, point 5).
/// A relative range stays relative, and a write without one clears it.
#[tokio::test]
async fn the_time_range_is_kept_in_the_layout() {
    use hlin_stream::layout::SurfaceRange;

    let (app, _, _) = shell().await;
    let (_, home) = call(&app, get("/api/layouts/home")).await;
    let mut layout: LayoutDocument = serde_json::from_value(home).expect("a layout");
    let id = layout.id.clone().expect("an identity");
    assert_eq!(layout.time_range, None, "nobody chose one yet");

    for kept in [
        Some(SurfaceRange::Last { seconds: 21_600 }),
        Some(SurfaceRange::Between(hlin_stream::TimeRange {
            from: chrono::DateTime::from_timestamp(1_790_200_000, 0).unwrap(),
            to: chrono::DateTime::from_timestamp(1_790_286_400, 0).unwrap(),
        })),
        None,
    ] {
        layout.time_range = kept;
        let (status, body) = call(
            &app,
            send(
                "PUT",
                &format!("/api/layouts/{id}"),
                &serde_json::to_value(&layout).expect("serialises"),
            ),
        )
        .await;
        assert_eq!(status, StatusCode::OK, "{body}");

        let (_, read) = call(&app, get(&format!("/api/layouts/{id}"))).await;
        let read: LayoutDocument = serde_json::from_value(read).expect("a layout");
        assert_eq!(read.time_range, kept);
    }
}

#[tokio::test]
async fn panels_added_by_the_browser_are_given_identities_and_survive_a_reload() {
    let (app, _, _) = shell().await;

    let (_, home) = call(&app, get("/api/layouts/home")).await;
    let mut layout: LayoutDocument = serde_json::from_value(home).expect("a layout");
    let id = layout.id.clone().expect("an identity");

    layout.items = items(vec![
        PanelInstanceDocument::new(
            PLATFORM,
            "throughput",
            Placement {
                x: 0,
                y: 0,
                w: 6,
                h: 4,
            },
        ),
        PanelInstanceDocument::new(
            OTHER,
            "queue-depth",
            Placement {
                x: 6,
                y: 0,
                w: 6,
                h: 4,
            },
        ),
    ]);

    let (status, body) = call(
        &app,
        send(
            "PUT",
            &format!("/api/layouts/{id}"),
            &serde_json::to_value(&layout).expect("serialises"),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK);

    let written: LayoutDocument = serde_json::from_value(body).expect("a layout");
    assert_eq!(panels(&written).len(), 2);
    for panel in &panels(&written) {
        assert!(
            panel.id.is_some(),
            "the shell assigns identity, so the stream has something to name"
        );
    }

    // A reload is a fresh GET, and it must show the same arrangement.
    let (_, reloaded) = call(&app, get(&format!("/api/layouts/{id}"))).await;
    let reloaded: LayoutDocument = serde_json::from_value(reloaded).expect("a layout");
    assert_eq!(panels(&reloaded).len(), 2);
    assert_eq!(panels(&reloaded)[0].position.w, 6);
    assert_eq!(panels(&reloaded)[1].position.x, 6);
    assert_eq!(
        panels(&reloaded)
            .iter()
            .map(|p| p.id.clone())
            .collect::<Vec<_>>(),
        panels(&written)
            .iter()
            .map(|p| p.id.clone())
            .collect::<Vec<_>>(),
        "and the same panels, not new ones"
    );
}

#[tokio::test]
async fn a_second_write_keeps_the_identities_the_first_one_assigned() {
    let (app, _, _) = shell().await;

    let (_, home) = call(&app, get("/api/layouts/home")).await;
    let mut layout: LayoutDocument = serde_json::from_value(home).expect("a layout");
    let id = layout.id.clone().expect("an identity");

    layout.items = items(vec![PanelInstanceDocument::new(
        PLATFORM,
        "throughput",
        Placement::default(),
    )]);
    let (_, first) = call(
        &app,
        send(
            "PUT",
            &format!("/api/layouts/{id}"),
            &serde_json::to_value(&layout).expect("serialises"),
        ),
    )
    .await;
    let mut first: LayoutDocument = serde_json::from_value(first).expect("a layout");
    let assigned = panels(&first)[0].id.clone().expect("an identity");

    // The viewer drags it. Same panel, new position.
    *first.items[0].position_mut() = Placement {
        x: 3,
        y: 2,
        w: 5,
        h: 3,
    };
    let (_, second) = call(
        &app,
        send(
            "PUT",
            &format!("/api/layouts/{id}"),
            &serde_json::to_value(&first).expect("serialises"),
        ),
    )
    .await;
    let second: LayoutDocument = serde_json::from_value(second).expect("a layout");

    assert_eq!(
        panels(&second)[0].id.as_deref(),
        Some(assigned.as_str()),
        "moving a panel does not make it a different panel, or the open stream \
         would stop naming it"
    );
    assert_eq!(panels(&second)[0].position.x, 3);
}

#[tokio::test]
async fn a_layout_of_every_item_type_is_stored_and_read_back() {
    let (app, _, _) = shell().await;

    let (_, home) = call(&app, get("/api/layouts/home")).await;
    let layout: LayoutDocument = serde_json::from_value(home).expect("a layout");
    let id = layout.id.clone().expect("an identity");

    let body = serde_json::json!({
        "title": "Shell",
        "visibility": "personal",
        "items": [
            { "type": "bar", "id": "top", "position": { "x": 0, "y": 0, "w": 12, "h": 1 } },
            { "type": "page-selector", "id": "nav", "style": "tabs", "target": "main",
              "position": { "x": 0, "y": 1, "w": 12, "h": 1 },
              "groups": [ { "label": "Work", "pages": [
                  { "page": { "platform": PLATFORM, "path": "/board" }, "label": "Board" },
                  { "view": "settings" }
              ] } ] },
            { "type": "content", "id": "main", "initial": { "view": "settings" },
              "position": { "x": 0, "y": 2, "w": 12, "h": 6 } },
            { "type": "panel", "platform_id": PLATFORM, "panel_key": "throughput",
              "position": { "x": 0, "y": 8, "w": 6, "h": 4 } }
        ]
    });
    let (status, written) = call(&app, send("PUT", &format!("/api/layouts/{id}"), &body)).await;
    assert_eq!(status, StatusCode::OK, "{written}");

    let (_, reloaded) = call(&app, get(&format!("/api/layouts/{id}"))).await;
    let reloaded: LayoutDocument = serde_json::from_value(reloaded).expect("a layout");
    let kinds: Vec<&str> = reloaded.items.iter().map(|item| item.type_name()).collect();
    assert_eq!(kinds, ["bar", "page-selector", "content", "panel"]);
    let ids: Vec<Option<&str>> = reloaded.items.iter().map(|item| item.id()).collect();
    assert_eq!(&ids[..3], [Some("top"), Some("nav"), Some("main")]);
    assert!(ids[3].is_some(), "the panel was given an identity");
    assert_eq!(
        serde_json::to_value(&reloaded.items[1]).expect("serialises"),
        body["items"][1],
        "the selector comes back as it was sent"
    );
}

#[tokio::test]
async fn an_item_of_an_unknown_type_is_refused_with_a_reason() {
    let (app, _, _) = shell().await;

    let (_, home) = call(&app, get("/api/layouts/home")).await;
    let layout: LayoutDocument = serde_json::from_value(home).expect("a layout");
    let id = layout.id.clone().expect("an identity");

    let body = serde_json::json!({
        "title": "Shell",
        "visibility": "personal",
        "items": [ { "type": "clock", "id": "c" } ]
    });
    let (status, answer) = call(&app, send("PUT", &format!("/api/layouts/{id}"), &body)).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let reason = answer["error"].as_str().expect("a reason");
    assert!(reason.contains("`clock`"), "{reason}");

    let (_, reloaded) = call(&app, get(&format!("/api/layouts/{id}"))).await;
    let reloaded: LayoutDocument = serde_json::from_value(reloaded).expect("a layout");
    assert!(reloaded.items.is_empty(), "nothing was written");
}

#[tokio::test]
async fn a_position_off_the_grid_is_pulled_back_rather_than_refused() {
    let (app, _, _) = shell().await;

    let (_, home) = call(&app, get("/api/layouts/home")).await;
    let mut layout: LayoutDocument = serde_json::from_value(home).expect("a layout");
    let id = layout.id.clone().expect("an identity");

    layout.items = items(vec![PanelInstanceDocument {
        position: Placement {
            x: 11,
            y: 0,
            w: 6,
            h: 0,
        },
        ..PanelInstanceDocument::new(PLATFORM, "throughput", Placement::default())
    }]);

    let (status, body) = call(
        &app,
        send(
            "PUT",
            &format!("/api/layouts/{id}"),
            &serde_json::to_value(&layout).expect("serialises"),
        ),
    )
    .await;
    assert_eq!(
        status,
        StatusCode::OK,
        "a bad position is not a bad request"
    );

    let written: LayoutDocument = serde_json::from_value(body).expect("a layout");
    let position = panels(&written)[0].position;
    assert_eq!(position.x, 6, "pulled left until the panel fits");
    assert_eq!(position.h, 1, "and given a height it can be seen at");
}

#[tokio::test]
async fn a_layout_belonging_to_someone_else_is_readable_and_not_writable() {
    let (app, store, config) = shell().await;

    // A layout somebody else published. The development principal can see it,
    // because it is published, and cannot write it, because it is not theirs.
    let theirs = store
        .create_layout(hlin::store::NewLayout {
            owner: "grace".to_string(),
            title: "Theirs".to_string(),
            visibility: hlin::store::Visibility::Published,
            forked_from: None,
            time_range: None,
            items: vec![],
        })
        .await
        .expect("the store accepts it");

    let (status, body) = call(&app, get(&format!("/api/layouts/{}", theirs.id))).await;
    assert_eq!(status, StatusCode::OK);
    let document: LayoutDocument = serde_json::from_value(body).expect("a layout");
    assert!(
        !document.editable,
        "the browser is told plainly rather than left to infer it"
    );

    let (status, _) = call(
        &app,
        send(
            "PUT",
            &format!("/api/layouts/{}", theirs.id),
            &serde_json::to_value(&document).expect("serialises"),
        ),
    )
    .await;
    assert_eq!(
        status,
        StatusCode::FORBIDDEN,
        "not a 404: hiding a layout they can see would make forking senseless"
    );

    // Forking is the write path that is open to them.
    let (status, body) = call(
        &app,
        send(
            "POST",
            &format!("/api/layouts/{}/fork", theirs.id),
            &serde_json::Value::Null,
        ),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    let forked: LayoutDocument = serde_json::from_value(body).expect("a layout");
    assert!(forked.editable);
    assert_eq!(
        forked.owner,
        config
            .principal_from(&axum::http::HeaderMap::new())
            .known()
            .expect("the dev authenticator always answers")
            .sub
    );
    assert_ne!(forked.id, document.id);
}

#[tokio::test]
async fn a_personal_layout_someone_else_owns_is_not_admitted_to_exist() {
    let (app, store, _) = shell().await;

    let theirs = store
        .create_layout(hlin::store::NewLayout::personal("grace", "Private"))
        .await
        .expect("the store accepts it");

    let (status, _) = call(&app, get(&format!("/api/layouts/{}", theirs.id))).await;
    assert_eq!(
        status,
        StatusCode::NOT_FOUND,
        "knowing the link is the permission, and this principal does not have it"
    );
}

#[tokio::test]
async fn an_identifier_that_is_not_one_is_a_not_found_rather_than_a_panic() {
    let (app, _, _) = shell().await;

    let (status, _) = call(&app, get("/api/layouts/not-a-uuid")).await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    let (status, _) = call(&app, get(&format!("/api/layouts/{}", uuid::Uuid::new_v4()))).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn a_deleted_layout_is_gone() {
    let (app, _, _) = shell().await;

    let (_, home) = call(&app, get("/api/layouts/home")).await;
    let layout: LayoutDocument = serde_json::from_value(home).expect("a layout");
    let id = layout.id.clone().expect("an identity");

    let (status, _) = call(
        &app,
        send(
            "DELETE",
            &format!("/api/layouts/{id}"),
            &serde_json::Value::Null,
        ),
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT);

    let (status, _) = call(&app, get(&format!("/api/layouts/{id}"))).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn two_requests_arriving_together_get_the_same_surface() {
    // The browser posts its parameters and opens its stream from the same tick,
    // so these two arrive together every time a layout is written. When the
    // shell built a surface for each, the second won the map and the first went
    // on running with a browser attached to it — receiving frames from a
    // generation that browser had already moved past, and discarding every one.
    // The panels sat in their loading skeletons and nothing anywhere said why.
    let config = Arc::new(config());
    let issuer = Arc::new(hlin_identity::Issuer::generate("hlin"));
    let store: Arc<dyn Store> = Arc::new(MemoryStore::new());
    let registry = Arc::new(
        Registry::new(&config, issuer.clone(), store.clone(), Arc::new(Everywhere))
            .expect("registry builds"),
    );
    registry.poll_all().await;

    let surfaces = Arc::new(hlin::surfaces::Surfaces::new());
    let state = AppState {
        config: config.clone(),
        registry,
        issuer,
        surfaces: surfaces.clone(),
        store: store.clone(),
        client: reqwest::Client::new(),
        stream_client: reqwest::Client::new(),
        proxy_client: hlin::clients::Clients::plain().proxying,
        compressed: Default::default(),
        streams: Arc::new(hlin::stream::streams::Streams::new()),
    };

    let layout = store
        .create_layout(hlin::store::NewLayout::personal(
            config
                .principal_from(&axum::http::HeaderMap::new())
                .known()
                .expect("the dev authenticator always answers")
                .sub,
            "Together",
        ))
        .await
        .expect("the store accepts it");
    let id = layout.id.to_string();

    let headers = axum::http::HeaderMap::new();
    let principal = config
        .principal_from(&headers)
        .known()
        .expect("the dev authenticator always answers");
    let (first, second) = tokio::join!(
        surfaces.for_surface(&id, &principal, &state),
        surfaces.for_surface(&id, &principal, &state)
    );

    let first = first.expect("a surface");
    let second = second.expect("a surface");

    assert!(
        Arc::ptr_eq(&first, &second),
        "both callers must get the one surface; a second would be orphaned the \
         moment it was inserted, taking its subscriber's frames with it"
    );
}

#[tokio::test]
async fn a_surface_nobody_is_watching_stops_asking_its_platforms() {
    // A surface used to run until the process exited. `Surfaces` only shrank on
    // a layout write, `run` was a loop with no exit, and nothing consulted the
    // subscriber count — so a closed tab, a browser navigated away, or a
    // reconnect that got a new key each left a driver fetching every panel on
    // that surface forever. The demo was measured sending 84 and 151 requests a
    // second to its two sample platforms with nobody watching at all. A
    // surface fetches nothing now, but it still holds event streams open.
    //
    // The grace itself is thirty seconds, which no unit test should sit through.
    // What is asserted here is the decision `release` makes, which is the part
    // with the race in it: the driver asks, and the answer depends on whether a
    // browser has attached by the time the lock is taken.
    let config = Arc::new(config());
    let issuer = Arc::new(hlin_identity::Issuer::generate("hlin"));
    let store: Arc<dyn Store> = Arc::new(MemoryStore::new());
    let registry = Arc::new(
        Registry::new(&config, issuer.clone(), store.clone(), Arc::new(Everywhere))
            .expect("registry builds"),
    );
    registry.poll_all().await;

    let surfaces = Arc::new(hlin::surfaces::Surfaces::new());
    let state = AppState {
        config: config.clone(),
        registry,
        issuer,
        surfaces: surfaces.clone(),
        store: store.clone(),
        client: reqwest::Client::new(),
        stream_client: reqwest::Client::new(),
        proxy_client: hlin::clients::Clients::plain().proxying,
        compressed: Default::default(),
        streams: Arc::new(hlin::stream::streams::Streams::new()),
    };

    let layout = store
        .create_layout(hlin::store::NewLayout::personal(
            config
                .principal_from(&axum::http::HeaderMap::new())
                .known()
                .expect("the dev authenticator always answers")
                .sub,
            "Unwatched",
        ))
        .await
        .expect("the store accepts it");
    let id = layout.id.to_string();
    let headers = axum::http::HeaderMap::new();
    let principal = config
        .principal_from(&headers)
        .known()
        .expect("the dev authenticator always answers");
    // One surface per layout, whoever looks (HLIN-A-0017 amends the dedup
    // per principal of HLIN-A-0004): nothing is fetched as a viewer.
    let key = id.clone();

    let running = surfaces
        .for_surface(&id, &principal, &state)
        .await
        .expect("a surface");

    // With a browser attached, the driver must be told to keep going. This is
    // the case that matters: releasing here would strand the subscriber.
    let watching = running.subscribe();
    assert_eq!(running.viewers(), 1);
    assert!(
        !surfaces.release(&key, &running).await,
        "a surface with a subscriber must not be released"
    );

    // The same surface is still the one being served, so the browser that was
    // attached is still attached to what the shell will hand the next caller.
    let again = surfaces
        .for_surface(&id, &principal, &state)
        .await
        .expect("a surface");
    assert!(Arc::ptr_eq(&running, &again));

    // The browser goes.
    drop(watching);
    assert_eq!(running.viewers(), 0);
    assert!(
        surfaces.release(&key, &running).await,
        "a surface nobody is watching is released"
    );

    // And it is gone from the map, so the next subscriber builds a fresh one
    // rather than attaching to a driver that has stopped.
    let rebuilt = surfaces
        .for_surface(&id, &principal, &state)
        .await
        .expect("a surface");
    assert!(
        !Arc::ptr_eq(&running, &rebuilt),
        "a released surface must not be handed out again"
    );

    // Releasing a surface the map no longer holds is not an error, and must not
    // remove whatever replaced it: a driver that decided to stop while its key
    // was reused would otherwise take the new surface down with it.
    assert!(surfaces.release(&key, &running).await);
    let survivor = surfaces
        .for_surface(&id, &principal, &state)
        .await
        .expect("a surface");
    assert!(
        Arc::ptr_eq(&rebuilt, &survivor),
        "an old driver releasing must not remove the surface that replaced it"
    );
}

#[tokio::test]
async fn a_browser_that_falls_behind_keeps_its_stream() {
    // Tokio's broadcast receiver reports `Lagged(n)` when a subscriber falls
    // more than the buffer behind, then carries on from the oldest frame it
    // still holds. The handler read frames with `while let Ok(..)`, which
    // treated that like a closed channel and ended the stream.
    //
    // It healed by accident — `EventSource` reconnects and the shell resends
    // everything — and that accident hid the cost: a background tab or a slow
    // link became a reconnect loop, each turn a `for_surface` call and a
    // full-state send, for a browser that only needed to skip ahead.
    let (frames, mut receiver) = tokio::sync::broadcast::channel::<u8>(4);

    for value in 0..8u8 {
        let _ = frames.send(value);
    }

    // Four sent past a buffer of four: the oldest are gone.
    let missed = match receiver.recv().await {
        Err(tokio::sync::broadcast::error::RecvError::Lagged(missed)) => missed,
        other => panic!("expected the receiver to report lagging, got {other:?}"),
    };
    assert_eq!(missed, 4);

    // The important part, and the whole reason skipping is safe: the channel is
    // still open and delivers what is current. A handler that treats `Lagged`
    // as the end throws this away.
    assert_eq!(
        receiver.recv().await.expect("the stream survives lagging"),
        4,
        "a lagging receiver resumes at the oldest frame still held"
    );

    let _ = frames.send(99);
    assert_eq!(receiver.recv().await.expect("still open"), 5);
}

// -- Who is asking --------------------------------------------------------

fn trusted_header_config() -> Config {
    let mut config = config();
    config.auth = AuthConfig::TrustedHeader {
        header: "x-forwarded-user".to_string(),
        groups_header: Some("x-forwarded-groups".to_string()),
        name_header: None,
        admin_groups: vec![],
        acknowledge_proxy_required: true,
    };
    config
}

#[test]
fn a_request_without_the_header_names_nobody() {
    // The whole point. Before this, `Config::principal()` took no arguments and
    // returned the same person for every request, so ownership and visibility
    // were implemented, tested, and unable to do anything.
    let config = trusted_header_config();

    assert!(
        config
            .principal_from(&axum::http::HeaderMap::new())
            .known()
            .is_none(),
        "a request carrying no principal must name nobody, so the extractor can refuse it"
    );

    let mut headers = axum::http::HeaderMap::new();
    headers.insert("x-forwarded-user", "  ".parse().unwrap());
    assert!(
        config.principal_from(&headers).known().is_none(),
        "an empty header is not a principal either"
    );
}

#[test]
fn the_header_is_the_principal_and_groups_come_with_it() {
    let config = trusted_header_config();

    let mut headers = axum::http::HeaderMap::new();
    headers.insert("x-forwarded-user", "ada".parse().unwrap());
    headers.insert("x-forwarded-groups", "oncall, platform ,".parse().unwrap());

    let principal = config
        .principal_from(&headers)
        .known()
        .expect("a principal");
    assert_eq!(principal.sub, "ada");
    assert_eq!(
        principal.groups,
        vec!["oncall".to_string(), "platform".to_string()],
        "groups are trimmed and empties dropped, because a proxy's list often has both"
    );

    // Two requests, two people. This is the property every ownership rule in
    // the shell was written against and could not previously exhibit.
    let mut other = axum::http::HeaderMap::new();
    other.insert("x-forwarded-user", "grace".parse().unwrap());
    assert_eq!(config.principal_from(&other).known().unwrap().sub, "grace");
}

#[test]
fn trusted_header_must_acknowledge_what_it_trusts() {
    // The failure is silent: a shell reachable without going through the proxy
    // accepts whoever a caller claims to be, and nothing about that looks wrong
    // from the inside. So the configuration has to say so out loud.
    let mut config = trusted_header_config();
    config.auth = AuthConfig::TrustedHeader {
        header: "x-forwarded-user".to_string(),
        groups_header: None,
        name_header: None,
        admin_groups: vec![],
        acknowledge_proxy_required: false,
    };

    let refused = config.check().expect_err("this must not start");
    assert!(
        refused.to_string().contains("acknowledge_proxy_required"),
        "the refusal must say what to do about it: {refused}"
    );
}

#[tokio::test]
async fn a_layout_belongs_to_whoever_the_header_named() {
    // Ownership, exercised over the real router with two distinct principals —
    // which was impossible while every request was the same person.
    let (app, _store, _config) = shell_with(trusted_header_config()).await;

    let created = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/layouts")
                .header("content-type", "application/json")
                .header("x-forwarded-user", "ada")
                .body(Body::from(r#"{"title":"Ada's"}"#))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(created.status(), StatusCode::CREATED);

    let document: LayoutDocument = serde_json::from_slice(
        &axum::body::to_bytes(created.into_body(), usize::MAX)
            .await
            .unwrap(),
    )
    .unwrap();
    let id = document.id.expect("an id");

    // Grace may read it — a personal layout is open to anyone holding its link
    // (HLIN-A-0007) — but must not be able to change it.
    let refused = app
        .clone()
        .oneshot(
            Request::builder()
                .method("PUT")
                .uri(format!("/api/layouts/{id}"))
                .header("content-type", "application/json")
                .header("x-forwarded-user", "grace")
                .body(Body::from(
                    r#"{"title":"Grace's now","visibility":"personal","items":[]}"#,
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(
        refused.status(),
        StatusCode::FORBIDDEN,
        "a layout belongs to the principal who made it, and now that means something"
    );

    // And a request with no principal at all never reaches a handler.
    let anonymous = app
        .oneshot(
            Request::builder()
                .uri(format!("/api/layouts/{id}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(
        anonymous.status(),
        StatusCode::UNAUTHORIZED,
        "no header, no principal, no answer"
    );
}

// -- oidc -----------------------------------------------------------------
//
// The protocol itself is tested where it lives. What is worth asserting here is
// the seam: that a session cookie identifies its holder over the real router,
// that a request without one is refused before any handler runs, and that the
// refusal says where a person could go — which is the one thing a browser
// cannot work out for itself and the difference between "sign in" and "the
// proxy in front of this shell is broken".

fn oidc_config() -> Config {
    let mut config = config();
    config.auth = AuthConfig::Oidc(hlin::config::OidcConfig {
        issuer: "https://login.example.com".to_string(),
        client_id: "hlin".to_string(),
        client_secret_env: "HLIN_TEST_OIDC_SECRET".to_string(),
        public_url: "https://hlin.example.com".to_string(),
        scopes: vec!["openid".to_string()],
        groups_claim: "groups".to_string(),
        admin_claim: None,
        admin_values: vec![],
        session_hours: 12,
        cookie: Default::default(),
    });
    config
}

/// A session in the store, and the cookie header that names it.
async fn signed_in(store: &Arc<dyn Store>, subject: &str) -> String {
    let value = hlin::auth::unguessable();
    store
        .create_session(hlin::store::Session {
            id: hlin::auth::fingerprint(&value),
            subject: subject.to_string(),
            name: None,
            email: Some(format!("{subject}@example.com")),
            groups: vec![],
            admin_claim: vec![],
            created_at: chrono::Utc::now(),
            expires_at: chrono::Utc::now() + chrono::Duration::hours(1),
        })
        .await
        .expect("the store accepts a session");

    format!("hlin_session={value}")
}

#[tokio::test]
async fn a_session_cookie_is_who_the_holder_is() {
    let (app, store, _) = shell_with(oidc_config()).await;

    let ada = signed_in(&store, "ada").await;
    let created = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/layouts")
                .header("content-type", "application/json")
                .header("cookie", &ada)
                .body(Body::from(r#"{"title":"Ada's own"}"#))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(created.status(), StatusCode::CREATED);

    let bytes = axum::body::to_bytes(created.into_body(), 1 << 20)
        .await
        .unwrap();
    let layout: LayoutDocument = serde_json::from_slice(&bytes).expect("a layout");
    let id = layout.id.clone().expect("an identity");

    // Two sessions, two people — the property every ownership rule was written
    // against, now reached by cookie rather than by header.
    let grace = signed_in(&store, "grace").await;
    let refused = app
        .clone()
        .oneshot(
            Request::builder()
                .method("PUT")
                .uri(format!("/api/layouts/{id}"))
                .header("content-type", "application/json")
                .header("cookie", &grace)
                .body(Body::from(
                    r#"{"title":"Grace's now","visibility":"personal","items":[]}"#,
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(refused.status(), StatusCode::FORBIDDEN);
}

#[tokio::test]
async fn a_session_that_is_over_is_nobody() {
    let (app, store, _) = shell_with(oidc_config()).await;

    let value = hlin::auth::unguessable();
    store
        .create_session(hlin::store::Session {
            id: hlin::auth::fingerprint(&value),
            subject: "ada".to_string(),
            name: None,
            email: None,
            groups: vec![],
            admin_claim: vec![],
            created_at: chrono::Utc::now() - chrono::Duration::hours(13),
            expires_at: chrono::Utc::now() - chrono::Duration::hours(1),
        })
        .await
        .unwrap();

    let answer = app
        .oneshot(
            Request::builder()
                .uri("/api/config")
                .header("cookie", format!("hlin_session={value}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();

    assert_eq!(
        answer.status(),
        StatusCode::UNAUTHORIZED,
        "a session past its expiry is refused whether or not anything has swept it"
    );
}

#[tokio::test]
async fn a_forged_cookie_names_nobody() {
    let (app, _, _) = shell_with(oidc_config()).await;

    // The value is the credential, and it is stored as a hash — so a caller who
    // has seen the database still cannot produce a cookie, and one who invents
    // a value finds no session.
    let answer = app
        .oneshot(
            Request::builder()
                .uri("/api/config")
                .header("cookie", "hlin_session=not-a-session-anybody-issued")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();

    assert_eq!(answer.status(), StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn a_refusal_says_where_to_sign_in_only_where_there_is_somewhere() {
    // Two shells answer 401 to the same request, and a browser must do opposite
    // things about it: go and sign in, or show the person that something
    // upstream is broken. The status cannot carry that, so the body does.
    let (signing_in, _, _) = shell_with(oidc_config()).await;
    let (proxied, _, _) = shell_with(trusted_header_config()).await;

    let (status, body) = call(&signing_in, get("/api/config")).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert_eq!(
        body.get("login").and_then(|value| value.as_str()),
        Some("/auth/login"),
        "a shell that signs people in says so"
    );

    let (status, body) = call(&proxied, get("/api/config")).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert!(
        body.get("login").is_some_and(serde_json::Value::is_null),
        "a shell behind a proxy has nowhere to send anybody, and saying it did \
         would send them round a loop: {body}"
    );
}

#[tokio::test]
async fn the_sign_in_routes_exist_only_where_the_shell_signs_people_in() {
    let (signing_in, _, _) = shell_with(oidc_config()).await;
    let (proxied, _, _) = shell_with(trusted_header_config()).await;

    // Not asserting where it redirects to: that needs a provider. Asserting
    // that the route is *there*, and that the other shell does not pretend.
    let answer = proxied.oneshot(get("/auth/login")).await.unwrap();
    assert_eq!(
        answer.status(),
        StatusCode::NOT_FOUND,
        "a route that exists and cannot work is worse than one that does not"
    );

    let answer = signing_in.oneshot(get("/auth/login")).await.unwrap();
    assert_ne!(
        answer.status(),
        StatusCode::NOT_FOUND,
        "the shell that signs people in answers on its own login route"
    );
}

#[tokio::test]
async fn a_sessions_email_is_part_of_who_the_holder_is() {
    // Platforms decide on it (HLIN-I-0010, decision 7), so the principal a
    // session names has to carry it: the token is minted from that principal.
    let (app, store, _) = shell_with(oidc_config()).await;
    let ada = signed_in(&store, "ada").await;

    let answered = app
        .oneshot(
            Request::builder()
                .uri("/api/config")
                .header("cookie", &ada)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(answered.status(), StatusCode::OK);

    let bytes = axum::body::to_bytes(answered.into_body(), 1 << 20)
        .await
        .unwrap();
    let config: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(config["principal"]["email"], "ada@example.com");
    // And the front end is told where to end the session, so it can offer to.
    assert_eq!(config["sign_out"], "/auth/logout");
}

#[test]
fn oidc_refuses_a_configuration_that_would_fail_quietly() {
    // Each of these fails at the first sign-in otherwise, which is both later
    // and quieter: a shell that starts and then refuses everyone looks like an
    // outage, and by then nobody is watching the log that would explain it.
    unsafe { std::env::set_var("HLIN_TEST_OIDC_SECRET", "shh") };

    let sound = oidc_config();
    assert!(sound.auth.check().is_ok(), "{:?}", sound.auth.check());

    let refused = |mutate: fn(&mut hlin::config::OidcConfig)| {
        let mut config = oidc_config();
        let AuthConfig::Oidc(ref mut oidc) = config.auth else {
            unreachable!("this fixture is oidc")
        };
        mutate(oidc);
        config
            .auth
            .check()
            .expect_err("this configuration should not have been accepted")
    };

    // The issuer is where the shell fetches the keys it will trust to say who
    // somebody is. Over plain HTTP, anything on the path chooses those keys.
    assert!(refused(|oidc| oidc.issuer = "http://login.example.com".to_string()).contains("https"),);

    // Starting with the right characters is not being loopback.
    assert!(
        refused(|oidc| oidc.issuer = "http://localhost.example.com".to_string()).contains("https")
    );
    assert!(
        refused(|oidc| oidc.issuer = "http://127.0.0.1.example.com/dex".to_string())
            .contains("https")
    );

    // A cookie is the whole of a session.
    assert!(refused(|oidc| oidc.cookie.secure = false).contains("Secure"));

    // Strict strips the cookie from the provider's redirect, so a person would
    // arrive back signed in and apparently not, forever.
    assert!(
        refused(|oidc| oidc.cookie.same_site = "Strict".to_string()).contains("Lax"),
        "the one SameSite value that silently breaks the flow is named"
    );

    // No `openid`, no id token, nothing to learn anybody's identity from.
    assert!(refused(|oidc| oidc.scopes = vec!["profile".to_string()]).contains("openid"));

    // A local provider over plain http is the demo's Dex. A debug build allows
    // it, as it allows `dev`; a release build refuses it and says why.
    for local in [
        "http://127.0.0.1:5556/dex",
        "http://localhost:5556/dex",
        "http://[::1]:5556/dex",
    ] {
        let mut config = oidc_config();
        let AuthConfig::Oidc(ref mut oidc) = config.auth else {
            unreachable!("this fixture is oidc")
        };
        oidc.issuer = local.to_string();
        oidc.public_url = "http://localhost:8080".to_string();
        let checked = config.auth.check();
        if cfg!(debug_assertions) {
            assert!(checked.is_ok(), "{local}: {checked:?}");
        } else {
            assert!(checked.expect_err(local).contains("release build"));
        }
    }

    // A secret in the file would make the file a secret.
    assert!(
        refused(|oidc| oidc.client_secret_env = "HLIN_TEST_NOT_SET".to_string())
            .contains("HLIN_TEST_NOT_SET")
    );
}

// -- The shell at `/` (HLIN-T-0115) -----------------------------------------

#[tokio::test]
async fn the_built_in_shell_lists_a_persons_surfaces_and_the_platforms_pages() {
    use hlin_stream::layout::{LayoutItem, Page, SelectorStyle};

    let (app, _, _) = shell().await;

    let (status, body) = call(&app, get("/api/shell")).await;
    assert_eq!(status, StatusCode::OK);
    let shell: LayoutDocument = serde_json::from_value(body).expect("a surface");
    assert_eq!(shell.id, None, "not stored");
    assert!(!shell.editable, "not edited");
    assert_eq!(shell.visibility, hlin::shell::SHELL_VISIBILITY);

    // The same home `/api/layouts/home` gives, which a first visit created.
    let (_, home) = call(&app, get("/api/layouts/home")).await;
    let home: LayoutDocument = serde_json::from_value(home).expect("a layout");
    let home = home.id.expect("stored");

    let [
        LayoutItem::Bar(_),
        LayoutItem::PageSelector(selector),
        LayoutItem::Content(main),
    ] = shell.items.as_slice()
    else {
        panic!(
            "a bar, a selector and a content component: {:?}",
            shell.items
        );
    };
    assert_eq!(selector.style, SelectorStyle::Rail);
    assert_eq!(selector.target, hlin::shell::MAIN);
    assert_eq!(main.id.as_deref(), Some(hlin::shell::MAIN));
    assert_eq!(main.initial, Some(Page::Surface(home.clone())));

    let groups: Vec<(&str, Vec<&Page>)> = selector
        .groups
        .iter()
        .map(|group| {
            (
                group.label.as_str(),
                group.pages.iter().map(|page| &page.page).collect(),
            )
        })
        .collect();
    assert_eq!(groups[0].0, "Surfaces");
    assert_eq!(groups[0].1, vec![&Page::Surface(home)]);
    // Only the pages a module draws: smelter's `lists`, not its plain link or
    // the entry it was refused. Orebank has none, so no group.
    assert_eq!(groups.len(), 2, "{groups:?}");
    let pages = &selector.groups[1].pages;
    assert_eq!(pages.len(), 1);
    assert_eq!(pages[0].label.as_deref(), Some("Lists"));
    assert!(
        matches!(&pages[0].page, Page::Page(page) if page.platform == OTHER && page.path == "lists")
    );
}

#[tokio::test]
async fn an_operators_shell_is_served_as_written() {
    let path = std::env::temp_dir().join(format!("hlin-shell-test-{}.json", std::process::id()));
    std::fs::write(
        &path,
        r#"{ "title": "Ops", "items": [
            { "type": "content", "id": "main", "position": { "x": 0, "y": 0, "w": 12, "h": 8 },
              "initial": { "view": "about" } }
        ] }"#,
    )
    .expect("write");

    let (app, _, _) = shell_with(Config {
        default_surface: Some(path.clone()),
        ..config()
    })
    .await;

    let (status, body) = call(&app, get("/api/shell")).await;
    let _ = std::fs::remove_file(&path);
    assert_eq!(status, StatusCode::OK);
    let shell: LayoutDocument = serde_json::from_value(body).expect("a surface");
    assert_eq!(shell.title, "Ops");
    assert_eq!(shell.items.len(), 1);
    assert!(!shell.editable);
}
