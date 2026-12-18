# hlin-platform

The server side of a platform that [Hlin](https://github.com/colliery-io/hlin)
hosts. Hlin is one place to work across many platforms: each platform ships
its own UI as a module, and the shell shows the module in a sandboxed frame.
This crate does what each platform must do so that the shell can host it:

1. **Serve under one base path**, `/hlin` unless you choose another. The
   `base_url` of the platform in the shell's configuration ends in it. Any
   unknown path under it is 404.
2. **Serve the manifest** at `/.well-known/hlin.json`, to anyone.
3. **Serve the module files** under the `assets` prefix, to anyone, with
   `ETag`s and the correct caching.
4. **Check the token on each request**: the shell's signed token, for this
   platform. A write needs a token bound to its method and path, so a read
   token cannot make a write. The rules are in `hlin-identity`.
5. **Honour `Idempotency-Key`** on each write: a retry gets the first answer
   again, and the write is not done twice.
6. **Announce each change** on an event stream, so that each module fetches
   again.
7. **Refuse in words for a person**: `{ "message" }`, which the shell passes
   to the module unchanged.

The framework is [axum](https://docs.rs/axum). The routes of your platform are
axum handlers on `Platform<S>`, where `S` is your state. The crate decides
nothing about who may do what: your handlers decide, from the claims of the
token and from your own data.

## A platform of one panel

```rust,no_run
use axum::{Json, Router, extract::State, routing::{get, post}};
use hlin_manifest::manifest::Manifest;
use hlin_platform::{BASE, ModuleFiles, Platform, Refusal, Reply, Viewer, Write};

type Tasks = Vec<String>;

async fn list(State(platform): State<Platform<Tasks>>, Viewer(_): Viewer) -> Json<Tasks> {
    Json(platform.read(Tasks::clone))
}

async fn add(State(platform): State<Platform<Tasks>>, write: Write) -> axum::response::Response {
    platform.write(&write, |tasks, _who| {
        let task: String = write.json("Send the task as a JSON string")?;
        if task.trim().is_empty() {
            return Err(Refusal::bad_request("A task needs some words"));
        }
        tasks.push(task);
        Ok(Reply::created(&*tasks))
    })
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    // One panel, its module, and the routes that the module may call.
    let manifest: Manifest = serde_json::from_value(serde_json::json!({
        "schema_version": 1, "contract_version": "1.0.0",
        "platform": { "id": "tasks", "name": "Tasks" },
        "panels": [{ "key": "tasks", "title": "Tasks",
                     "ui": { "entry": "/ui/tasks/index.html", "bridge": 1 } }],
        "health": "api/health", "events": "api/events", "assets": "/ui/",
        "routes": { "read": ["/api/"], "write": ["/api/"] },
    }))?;
    if let Some(defect) = hlin_platform::defects(&manifest) {
        anyhow::bail!("the shell would refuse this manifest: {defect}");
    }
    // Trust the tokens of the shell: its keys are at
    // `{shell}/.well-known/hlin-keys.json`.
    let verifier = hlin_platform::shell_verifier("http://127.0.0.1:8080");
    let platform = Platform::new(manifest, Tasks::new(), verifier)
        .with_module("tasks", ModuleFiles::read("module/dist".as_ref())?);
    let api = Router::new().route("/api/tasks", get(list)).route("/api/tasks/add", post(add));

    let listener = tokio::net::TcpListener::bind("127.0.0.1:8090").await?;
    axum::serve(listener, platform.router(BASE, api)).await?;
    Ok(())
}
```

The shell's `base_url` for this platform is `http://127.0.0.1:8090/hlin`. The
tests of this crate run the same platform (`tests/one_panel.rs`).

`hlin_platform` also gives `hlin_identity` and `hlin_manifest`, so a platform
names one Hlin crate on the server side. To start from a template that has
this server and a module, see `templates/panel` in the repository of Hlin.

## What you add

- **The module**: a Leptos module built with `hlin-module`, or any page that
  talks to the shell over the bridge. Serve its build with `ModuleFiles`.
- **Your own UI**, if the platform has one: serve the same handlers in a
  second tree, outside the base. Put `SignedIn` on each request of that tree
  after your own sign-in, and `Viewer` and `Write` take that person.
- **A store**: the state `S` is in memory. Keep in it what you load from your
  own store, or keep a handle to the store in it.

## Licence

MIT.
