//! The platform of the README, run on a real socket and called as the shell
//! calls it: a token minted by a real issuer for each person, a bound token on
//! a write, and an `Idempotency-Key`.

use std::sync::Arc;

use axum::response::Response;
use axum::routing::{get, post};
use axum::{Json, Router, extract::State};
use futures::StreamExt;
use hlin_identity::{BoundRequest, Issuer, Principal, Verifier};
use hlin_manifest::manifest::Manifest;
use hlin_platform::{BASE, Change, ModuleFiles, Platform, Refusal, Reply, SignedIn, Viewer, Write};
use serde_json::{Value, json};

type Tasks = Vec<String>;

/// The manifest of the README.
fn manifest() -> Manifest {
    serde_json::from_value(json!({
        "schema_version": 2, "contract_version": "1.0.0",
        "platform": { "id": "tasks", "name": "Tasks" },
        "panels": [{ "key": "tasks", "title": "Tasks",
                     "ui": { "entry": "/ui/tasks/index.html", "bridge": 1 } }],
        "health": "api/health", "events": "api/events", "assets": "/ui/",
        "routes": { "read": ["/api/"], "write": ["/api/"] },
    }))
    .expect("a manifest")
}

async fn list(State(platform): State<Platform<Tasks>>, Viewer(_): Viewer) -> Json<Tasks> {
    Json(platform.read(Tasks::clone))
}

async fn add(State(platform): State<Platform<Tasks>>, write: Write) -> Response {
    platform.write(&write, |tasks, _who| {
        let task: String = write.json("Send the task as a JSON string")?;
        if task.trim().is_empty() {
            return Err(Refusal::bad_request("A task needs some words"));
        }
        tasks.push(task);
        Ok(Reply::created(&*tasks))
    })
}

/// A write that names its change, for the event stream.
async fn add_to(State(platform): State<Platform<Tasks>>, write: Write) -> Response {
    platform.write(&write, |tasks, _who| {
        tasks.push("listed".to_string());
        Ok(Reply::no_content().announcing(Change::panel("tasks").selecting("list", "home")))
    })
}

fn api() -> Router<Platform<Tasks>> {
    Router::new()
        .route("/api/tasks", get(list))
        .route("/api/tasks/add", post(add))
        .route("/api/tasks/home", post(add_to))
}

/// The platform, running, and a shell's worth of calling it.
struct Running {
    origin: String,
    issuer: Issuer,
    client: reqwest::Client,
}

struct Answered {
    status: u16,
    body: Value,
    replayed: bool,
}

async fn start() -> Running {
    let issuer = Issuer::generate("hlin");
    let verifier = Arc::new(Verifier::with_keys("hlin", issuer.jwks()));
    let module = ModuleFiles::from_files([
        ("index.html".to_string(), b"<!doctype html>".to_vec()),
        ("boot.js".to_string(), b"// boot".to_vec()),
    ]);
    let platform = Platform::new(manifest(), Tasks::new(), verifier).with_module("tasks", module);

    // The platform's own UI: the same handlers, outside the base, as one
    // person that its own sign-in knows.
    let own = api()
        .layer(axum::middleware::from_fn(
            |mut request: axum::extract::Request, next: axum::middleware::Next| async move {
                let claims = hlin_identity::Claims {
                    iss: "own".to_string(),
                    sub: "u-sam".to_string(),
                    aud: "tasks".to_string(),
                    iat: 0,
                    exp: i64::MAX,
                    jti: "own".to_string(),
                    name: Some("Sam".to_string()),
                    email: None,
                    groups: Vec::new(),
                    extra: Default::default(),
                };
                request.extensions_mut().insert(SignedIn(claims));
                next.run(request).await
            },
        ))
        .with_state(platform.clone());
    let app = platform.router(BASE, api()).merge(own);

    let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0))
        .await
        .expect("a loopback port");
    let origin = format!("http://{}", listener.local_addr().expect("an address"));
    tokio::spawn(async move { axum::serve(listener, app).await.expect("it serves") });
    Running {
        origin,
        issuer,
        client: reqwest::Client::new(),
    }
}

fn robin() -> Principal {
    Principal::new("u-robin").with_name("Robin")
}

impl Running {
    fn read_token(&self, who: &Principal, audience: &str) -> String {
        self.issuer.mint(who, audience).expect("a token")
    }

    fn write_token(&self, who: &Principal, audience: &str, method: &str, path: &str) -> String {
        let request = BoundRequest::new(method, path).expect("a request");
        self.issuer
            .mint_bound(who, audience, &request)
            .expect("a bound token")
    }

    async fn send(
        &self,
        method: &str,
        path: &str,
        token: Option<&str>,
        key: Option<&str>,
        body: Option<Value>,
    ) -> Answered {
        let url = format!("{}{path}", self.origin);
        let mut request = self.client.request(method.parse().expect("a method"), url);
        if let Some(token) = token {
            request = request.header(hlin_identity::IDENTITY_HEADER, token);
        }
        if let Some(key) = key {
            request = request.header("Idempotency-Key", key);
        }
        if let Some(body) = body {
            request = request.json(&body);
        }
        let response = request.send().await.expect("an answer");
        let status = response.status().as_u16();
        let replayed = response.headers().contains_key("idempotency-replayed");
        let text = response.text().await.expect("a body");
        let body = serde_json::from_str(&text).unwrap_or(Value::String(text));
        Answered {
            status,
            body,
            replayed,
        }
    }

    /// A write as the shell sends it: bound to the path below the base.
    async fn write(&self, who: &Principal, path: &str, key: &str, body: Value) -> Answered {
        let token = self.write_token(who, "tasks", "POST", path);
        self.send(
            "POST",
            &format!("/hlin{path}"),
            Some(&token),
            Some(key),
            Some(body),
        )
        .await
    }

    async fn tasks(&self) -> Value {
        let token = self.read_token(&robin(), "tasks");
        self.send("GET", "/hlin/api/tasks", Some(&token), None, None)
            .await
            .body
    }
}

#[test]
fn the_readme_manifest_is_one_the_shell_accepts() {
    assert_eq!(hlin_platform::defects(&manifest()), None);
}

#[tokio::test]
async fn the_manifest_health_and_module_files_are_served_to_anyone() {
    let tasks = start().await;
    let manifest = tasks
        .send("GET", "/hlin/.well-known/hlin.json", None, None, None)
        .await;
    assert_eq!(manifest.status, 200);
    assert_eq!(manifest.body["platform"]["id"], "tasks");
    let health = tasks
        .send("GET", "/hlin/api/health", None, None, None)
        .await;
    assert_eq!(health.body, json!({ "status": "ok" }));
    let entry = tasks
        .send("GET", "/hlin/ui/tasks/index.html", None, None, None)
        .await;
    assert_eq!(entry.status, 200);
}

#[tokio::test]
async fn nothing_unknown_under_the_base_is_answered() {
    let tasks = start().await;
    for missing in [
        "/hlin/ui/tasks/missing.js",
        "/hlin/ui/boot.js",
        "/hlin/ui/tasks/%2E%2E%2Fboot.js",
        "/hlin/api/nope",
        "/hlin/nope",
        "/.well-known/hlin.json",
    ] {
        let answer = tasks.send("GET", missing, None, None, None).await;
        assert_eq!(answer.status, 404, "{missing}");
    }
}

#[tokio::test]
async fn a_read_and_the_event_stream_need_a_token_for_this_platform() {
    let tasks = start().await;
    let other = tasks.read_token(&robin(), "another-platform");
    for path in ["/hlin/api/tasks", "/hlin/api/events"] {
        let none = tasks.send("GET", path, None, None, None).await;
        assert_eq!(none.status, 401, "{path} with no token");
        let elsewhere = tasks.send("GET", path, Some(&other), None, None).await;
        assert_eq!(
            elsewhere.status, 401,
            "{path} with a token for another platform"
        );
    }
    assert_eq!(tasks.tasks().await, json!([]));
}

#[tokio::test]
async fn a_write_with_a_token_of_another_platform_or_a_wrong_binding_is_refused() {
    let tasks = start().await;
    let send = |token: String| {
        let tasks = &tasks;
        async move {
            tasks
                .send(
                    "POST",
                    "/hlin/api/tasks/add",
                    Some(&token),
                    Some("k1"),
                    Some(json!("Water the plants")),
                )
                .await
                .status
        }
    };

    // Bound to this request, but for another platform.
    let other = tasks.write_token(&robin(), "another-platform", "POST", "/api/tasks/add");
    assert_eq!(send(other).await, 401);
    // A read token, as from a log.
    assert_eq!(send(tasks.read_token(&robin(), "tasks")).await, 401);
    // Bound to another path, and to another method.
    let path = tasks.write_token(&robin(), "tasks", "POST", "/api/tasks/home");
    assert_eq!(send(path).await, 401);
    let method = tasks.write_token(&robin(), "tasks", "DELETE", "/api/tasks/add");
    assert_eq!(send(method).await, 401);

    assert_eq!(tasks.tasks().await, json!([]), "nothing was written");

    // Bound to this request, for this platform.
    let right = tasks.write_token(&robin(), "tasks", "POST", "/api/tasks/add");
    assert_eq!(send(right).await, 201);
}

#[tokio::test]
async fn a_write_needs_a_key_and_a_key_is_honoured_per_person() {
    let tasks = start().await;
    let sam = Principal::new("u-sam").with_name("Sam");

    let token = tasks.write_token(&robin(), "tasks", "POST", "/api/tasks/add");
    let keyless = tasks
        .send(
            "POST",
            "/hlin/api/tasks/add",
            Some(&token),
            None,
            Some(json!("a")),
        )
        .await;
    assert_eq!(keyless.status, 400);
    assert_eq!(
        keyless.body,
        json!({ "message": "Writes need an Idempotency-Key" })
    );

    let first = tasks
        .write(&robin(), "/api/tasks/add", "k1", json!("a"))
        .await;
    assert_eq!(first.status, 201);
    let again = tasks
        .write(&robin(), "/api/tasks/add", "k1", json!("a"))
        .await;
    assert!(again.replayed);
    assert_eq!(again.body, first.body);
    let conflict = tasks
        .write(&robin(), "/api/tasks/add", "k1", json!("b"))
        .await;
    assert_eq!(conflict.status, 422);
    let sams = tasks.write(&sam, "/api/tasks/add", "k1", json!("b")).await;
    assert_eq!(sams.status, 201);
    assert!(!sams.replayed);

    assert_eq!(tasks.tasks().await, json!(["a", "b"]));
}

#[tokio::test]
async fn a_refusal_is_in_words_and_is_decided_again() {
    let tasks = start().await;
    let refused = tasks
        .write(&robin(), "/api/tasks/add", "k1", json!(" "))
        .await;
    assert_eq!(refused.status, 400);
    assert_eq!(
        refused.body,
        json!({ "message": "A task needs some words" })
    );
    let again = tasks
        .write(&robin(), "/api/tasks/add", "k1", json!(" "))
        .await;
    assert!(!again.replayed, "a refusal is not remembered");
    assert_eq!(tasks.tasks().await, json!([]));
}

#[tokio::test]
async fn each_write_is_announced_on_the_event_stream() {
    let tasks = start().await;
    let token = tasks.read_token(&robin(), "tasks");
    let response = tasks
        .client
        .get(format!("{}/hlin/api/events", tasks.origin))
        .header(hlin_identity::IDENTITY_HEADER, token)
        .send()
        .await
        .expect("the stream opens");
    assert_eq!(response.status(), 200);
    let mut body = Box::pin(response.bytes_stream());

    tasks
        .write(&robin(), "/api/tasks/add", "k1", json!("a"))
        .await;
    tasks
        .write(&robin(), "/api/tasks/home", "k2", json!(null))
        .await;

    let mut seen = String::new();
    let deadline = tokio::time::Instant::now() + std::time::Duration::from_secs(5);
    while seen.matches("event: changed").count() < 2 {
        let chunk = tokio::time::timeout_at(deadline, body.next())
            .await
            .expect("two changes in time")
            .expect("a chunk")
            .expect("bytes");
        seen.push_str(&String::from_utf8_lossy(&chunk));
    }
    let data: Vec<Value> = seen
        .lines()
        .filter_map(|line| line.strip_prefix("data: "))
        .filter_map(|data| serde_json::from_str(data).ok())
        .collect();
    assert_eq!(
        data,
        [
            json!({ "panel": "tasks" }),
            json!({ "panel": "tasks", "selections": { "list": ["home"] } }),
        ]
    );
}

#[tokio::test]
async fn the_platforms_own_tree_shares_the_handlers_and_never_reaches_the_base() {
    let tasks = start().await;
    let own = tasks
        .send(
            "POST",
            "/api/tasks/add",
            None,
            Some("k1"),
            Some(json!("own")),
        )
        .await;
    assert_eq!(own.status, 201);
    assert_eq!(tasks.tasks().await, json!(["own"]));

    // The person of the own tree is not a person under the base.
    let base = tasks.send("GET", "/hlin/api/tasks", None, None, None).await;
    assert_eq!(base.status, 401);
}
