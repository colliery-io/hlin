//! The server of {{ title }}: a platform of one panel.
//!
//! `platform` (see `Cargo.toml`) serves the manifest, the module files, the
//! token check and the event stream under `/hlin`. This file gives the
//! manifest and the address that the module fetches. Change `answer` to give
//! your own data. After a change, call `platform.announce()`: each open panel
//! then fetches again.
{% if example == "chart" %}
use std::collections::HashMap;
{%- endif %}
use std::time::{SystemTime, UNIX_EPOCH};

use axum::{Json, Router,{% if example == "chart" %} extract::Query,{% endif %} routing::get};
use platform::{BASE, ModuleFiles, Platform, Viewer};
use serde_json::{Value, json};

/// The key of the panel, which is also the id of the platform.
const PANEL: &str = "{{ name }}";

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let manifest = serde_json::from_value(json!({
        "schema_version": 2, "contract_version": "1.1.0",
        "platform": { "id": PANEL, "name": "{{ title }}" },
        "panels": [{ "key": PANEL, "title": "{{ title }}",
                     "ui": { "entry": format!("/ui/{PANEL}/index.html"), "bridge": 1 }{% if example == "chart" %},
                     "params": ["time_range"]{% endif %} }],
        "health": "api/health", "events": "api/events", "assets": "/ui/",
        "routes": { "read": ["/api/"], "write": [] },
    }))?;
    if let Some(defect) = platform::defects(&manifest) {
        anyhow::bail!("the shell would refuse this manifest: {defect}");
    }
    // The shell whose tokens this platform trusts.
    let shell = std::env::var("HLIN_SHELL").unwrap_or_else(|_| "http://127.0.0.1:8080".into());
    let module = ModuleFiles::read("module/dist".as_ref())?;
    let platform =
        Platform::new(manifest, (), platform::shell_verifier(&shell)).with_module(PANEL, module);
    let api = Router::new().route("{{ address }}", get(answer));

    let listener = tokio::net::TcpListener::bind("127.0.0.1:{{ port }}").await?;
    println!("Add this platform to the shell with base_url http://127.0.0.1:{{ port }}{BASE}");
    axum::serve(listener, platform.router(BASE, api)).await?;
    Ok(())
}
{% if example == "number" %}
/// The number: here, the second of the minute. Give your own.
async fn answer(Viewer(_): Viewer) -> Json<Value> {
    Json(json!(now_ms() / 1000 % 60))
}
{% elif example == "chart" %}
/// Sixty values over the time range of the surface (`from_ms`, `to_ms`, in
/// milliseconds), or over the last hour. Here, a wave. Give your own.
async fn answer(Viewer(_): Viewer, Query(range): Query<HashMap<String, i64>>) -> Json<Value> {
    let to = range.get("to_ms").copied().unwrap_or_else(now_ms);
    let from = range.get("from_ms").copied().unwrap_or(to - 3_600_000);
    let step = ((to - from) / 60).max(1);
    // A wave that turns once in about six hours.
    let wave = |at: i64| 50.0 + 30.0 * (at as f64 / 3_600_000.0).sin();
    let values: Vec<f64> = (0..60).map(|i| wave(from + i * step)).collect();
    Json(json!(values))
}
{% else %}
/// The rows of the table; the first row is the head. Here, the jobs of a
/// day. Give your own.
async fn answer(Viewer(_): Viewer) -> Json<Value> {
    let test = if now_ms() / 1000 % 60 < 30 {
        "running"
    } else {
        "done"
    };
    Json(json!([
        ["Job", "State"],
        ["build", "done"],
        ["test", test],
        ["deploy", "waiting"]
    ]))
}
{% endif %}
fn now_ms() -> i64 {
    let since = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();
    i64::try_from(since.as_millis()).unwrap_or(i64::MAX)
}
