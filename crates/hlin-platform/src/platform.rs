//! The running platform: its manifest, its state, who asks, and the routes
//! that each platform serves to the shell.
//!
//! The routes of a platform are axum handlers on [`Platform<S>`], where `S` is
//! its state. A handler takes [`Viewer`] to read and [`Write`] to change
//! something, and answers with [`Platform::read`] and [`Platform::write`].
//! [`Platform::routes`] adds the routes that no platform must write itself:
//! the manifest, health, the event stream and the module files.
//!
//! What [`Platform::write`] does for each write, in this order:
//!
//! 1. The [`Write`] extractor checked the token before the handler ran: the
//!    token names this platform, and it is bound to this method and path
//!    (`hlin-identity`). So a read token from a log cannot make a write.
//! 2. The `Idempotency-Key` is checked against what this person already did.
//!    A repeat gets the first answer again, with `Idempotency-Replayed`. The
//!    same key on a different request gets 422.
//! 3. The rule of the platform runs, under the one lock that also holds the
//!    keys. So the same key that arrives twice at once cannot act twice.
//! 4. A write that happened is remembered, the lock is released, and then the
//!    event stream is told. So a shell that fetches again at once cannot read
//!    the old state.
//!
//! A refusal is `{ "message" }`, written for the person who reads it. The
//! shell passes it to the module unchanged ([`Refusal`]).

use std::collections::{BTreeMap, HashMap};
use std::sync::{Arc, Mutex};

use axum::body::Bytes;
use axum::extract::{FromRef, FromRequest, FromRequestParts, Path, Request, State};
use axum::http::{Method, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::{Json, Router};
use hlin_identity::extract::{HlinRequestIdentity, IdentityState};
use hlin_identity::{Claims, Verifier};
use hlin_manifest::manifest::Manifest;
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use tokio::sync::broadcast;

use crate::files::ModuleFiles;
use crate::idempotency::{self, Answer, Fingerprint, IDEMPOTENCY_KEY, Remembered, Seen};

/// Where the shell finds a platform, unless the platform says otherwise. The
/// `base_url` of the platform in the shell's configuration ends in it.
pub const BASE: &str = "/hlin";

/// The largest write body that a platform reads, in bytes.
///
/// The shell has its own limit, which is larger. This one protects a platform
/// that runs with no shell in front of it.
pub const MAX_BODY_BYTES: usize = 64 * 1024;

/// A verified viewer, for a read: `Viewer(claims)` as a handler argument.
///
/// The shell's token, verified by `hlin-identity`: it names this platform and
/// it is not expired. A handler cannot run without one. On a request that
/// carries [`SignedIn`], the claims of [`SignedIn`] instead.
#[derive(Debug, Clone)]
pub struct Viewer(pub Claims);

impl<S> FromRequestParts<S> for Viewer
where
    IdentityState: FromRef<S>,
    S: Send + Sync,
{
    type Rejection = Response;

    async fn from_request_parts(
        parts: &mut axum::http::request::Parts,
        state: &S,
    ) -> Result<Self, Self::Rejection> {
        if let Some(SignedIn(claims)) = parts.extensions.get::<SignedIn>() {
            return Ok(Viewer(claims.clone()));
        }
        let HlinRequestIdentity(claims) =
            HlinRequestIdentity::from_request_parts(parts, state).await?;
        Ok(Viewer(claims))
    }
}

/// A person that the platform's own sign-in already knows.
///
/// For a platform that serves the same handlers to its own UI, outside the
/// Hlin base. A middleware of the platform puts this on a request after its
/// own sign-in, and then [`Viewer`] and [`Write`] take these claims and do not
/// look for a token. A caller cannot send it: only server code can put an
/// extension on a request.
///
/// Never put it on a request under the Hlin base. There, the token of the
/// shell is the only proof of who asks.
#[derive(Debug, Clone)]
pub struct SignedIn(pub Claims);

/// What a person is called, to show to other people: their name, else their
/// email, else their id.
pub fn display_name(claims: &Claims) -> String {
    claims
        .name
        .clone()
        .or_else(|| claims.email.clone())
        .unwrap_or_else(|| claims.sub.clone())
}

/// A `changed` event: which panel changed, and under which selections.
///
/// News, not data (HLIN-A-0011): what a panel shows can depend on who asks,
/// and only a fetch made as them can say. With no selection, the event
/// reaches each instance of the panel.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Change {
    panel: String,
    selections: BTreeMap<String, Vec<String>>,
}

impl Change {
    /// This panel changed, for each instance of it.
    pub fn panel(key: impl Into<String>) -> Self {
        Self {
            panel: key.into(),
            selections: BTreeMap::new(),
        }
    }

    /// Only the instances that select `value` for the parameter `param`.
    pub fn selecting(mut self, param: impl Into<String>, value: impl Into<String>) -> Self {
        self.selections
            .entry(param.into())
            .or_default()
            .push(value.into());
        self
    }

    /// The `data` of the event.
    pub fn data(&self) -> Value {
        if self.selections.is_empty() {
            json!({ "panel": self.panel })
        } else {
            json!({ "panel": self.panel, "selections": self.selections })
        }
    }
}

/// A platform, running: its manifest, its state, and who to tell of changes.
///
/// Cheap to clone: each clone is the same platform.
pub struct Platform<S> {
    inner: Arc<Inner<S>>,
}

impl<S> Clone for Platform<S> {
    fn clone(&self) -> Self {
        Self {
            inner: self.inner.clone(),
        }
    }
}

struct Inner<S> {
    manifest: Manifest,
    identity: IdentityState,
    /// The state and the keys acted on, behind one lock, so the check of a
    /// key and the act cannot interleave with the same key that arrives twice
    /// at once.
    held: Mutex<Held<S>>,
    /// Tells each open event stream what changed.
    told: broadcast::Sender<Change>,
    /// The module files, by the directory of their panel's entry.
    modules: HashMap<String, ModuleFiles>,
}

struct Held<S> {
    state: S,
    remembered: Remembered,
}

impl<S> FromRef<Platform<S>> for IdentityState {
    fn from_ref(platform: &Platform<S>) -> Self {
        platform.inner.identity.clone()
    }
}

impl<S: Send + 'static> Platform<S> {
    /// A platform that serves `manifest`, starts from `state`, and trusts the
    /// tokens that `verifier` accepts.
    ///
    /// The id of the platform is `manifest.platform.id`. Each token must name
    /// it as its audience, so a token minted for another platform is refused.
    pub fn new(manifest: Manifest, state: S, verifier: Arc<Verifier>) -> Self {
        // A backlog of sixty-four is generous: a subscriber that falls behind
        // is told once that each panel changed, which is true and enough.
        let (told, _) = broadcast::channel(64);
        Self {
            inner: Arc::new(Inner {
                identity: IdentityState {
                    verifier,
                    audience: manifest.platform.id.clone(),
                },
                manifest,
                held: Mutex::new(Held {
                    state,
                    remembered: Remembered::default(),
                }),
                told,
                modules: HashMap::new(),
            }),
        }
    }

    /// Serve `files` as the module of the panel `panel`, from the directory of
    /// the panel's `ui.entry`: `/ui/tasks/index.html` gives `/ui/tasks/{file}`.
    ///
    /// # Panics
    ///
    /// If the manifest has no panel `panel` with a `ui`, or if this platform
    /// was cloned already. Call it when you make the platform.
    pub fn with_module(mut self, panel: &str, files: ModuleFiles) -> Self {
        let inner = Arc::get_mut(&mut self.inner)
            .expect("with_module is called before the platform is cloned");
        let entry = inner
            .manifest
            .panel(panel)
            .and_then(|panel| panel.ui.as_ref())
            .map(|ui| ui.entry.clone())
            .unwrap_or_else(|| panic!("the manifest has no panel {panel:?} with a ui"));
        let dir = match entry.rfind('/') {
            Some(slash) => entry[..=slash].to_string(),
            None => "/".to_string(),
        };
        inner.modules.insert(dir, files);
        self
    }

    /// The id of the platform: its `platform.id`, and the audience that each
    /// token must name.
    pub fn id(&self) -> &str {
        &self.inner.manifest.platform.id
    }

    /// The manifest that this platform serves.
    pub fn manifest(&self) -> &Manifest {
        &self.inner.manifest
    }

    /// Look at the state. For a read.
    pub fn read<T>(&self, look: impl FnOnce(&S) -> T) -> T {
        look(&self.inner.held.lock().expect("not poisoned").state)
    }

    /// Make a write, once: the key, the lock, the rule, the memory of what was
    /// done, and the event stream (the module docs give the order).
    ///
    /// `act` is the rule of the platform. It decides from the state and the
    /// person who asks, changes the state if it allows the write, and says
    /// what to answer. A refusal changes nothing and is not remembered, so a
    /// retry is decided again.
    pub fn write(
        &self,
        write: &Write,
        act: impl FnOnce(&mut S, &Claims) -> Result<Reply, Refusal>,
    ) -> Response {
        let request = Fingerprint::new(write.method.as_str(), &write.path, &write.body);
        let who = &write.claims.sub;
        let mut held = self.inner.held.lock().expect("not poisoned");

        match held.remembered.check(who, &write.key, &request) {
            Seen::Again(answer) => return answer.respond(true),
            Seen::Conflict => {
                return Refusal::new(
                    StatusCode::UNPROCESSABLE_ENTITY,
                    "This Idempotency-Key was already used for a different request",
                )
                .into_response();
            }
            Seen::New => {}
        }

        match act(&mut held.state, &write.claims) {
            Ok(reply) => {
                let changes = reply.changes.clone();
                let answer = reply.into_answer();
                held.remembered
                    .remember(who, &write.key, request, answer.clone());
                drop(held);
                if changes.is_empty() {
                    self.announce();
                } else {
                    for change in changes {
                        self.announce_change(change);
                    }
                }
                answer.respond(false)
            }
            Err(refusal) => refusal.into_response(),
        }
    }

    /// Tell each open event stream that each panel of this platform changed.
    ///
    /// [`Platform::write`] calls this after each write that happened, unless
    /// its [`Reply`] names its changes. Call it yourself only for a change
    /// that nobody wrote, for example a change from a clock.
    pub fn announce(&self) {
        for panel in &self.inner.manifest.panels {
            self.announce_change(Change::panel(panel.key.clone()));
        }
    }

    /// Tell each open event stream of this one change.
    pub fn announce_change(&self, change: Change) {
        // Fails only when nobody listens, which is not worth a word.
        let _ = self.inner.told.send(change);
    }

    /// How many event streams are open. For a test that must not announce
    /// before somebody listens.
    pub fn listeners(&self) -> usize {
        self.inner.told.receiver_count()
    }

    /// The surface for the shell, relative to the base, with `api` (the routes
    /// of the platform) in it:
    ///
    /// | Method | Path | What |
    /// |---|---|---|
    /// | `GET` | `/.well-known/hlin.json` | The manifest, to anyone |
    /// | the manifest's `health` | | Health, to anyone |
    /// | the manifest's `events` | | `changed` after each change, to a verified viewer |
    /// | `GET` | the directory of a module's entry, then `{file}` | The module files, to anyone: the shell fetches them as itself |
    ///
    /// Any other path is 404, never a page of the platform's own UI: a shell
    /// that asked for a module file and got a web page would try to run it.
    /// Nest it under the base with [`Platform::router`], or yourself.
    pub fn routes(&self, api: Router<Platform<S>>) -> Router {
        let manifest = &self.inner.manifest;
        let mut routes = api
            .route("/.well-known/hlin.json", get(serve_manifest::<S>))
            .route(&from_root(&manifest.health), get(health));
        if let Some(events_path) = &manifest.events {
            routes = routes.route(&from_root(events_path), get(events::<S>));
        }
        for (dir, files) in &self.inner.modules {
            let files = files.clone();
            routes = routes.route(
                &format!("{dir}{{file}}"),
                get(
                    move |Path(name): Path<String>, headers: axum::http::HeaderMap| async move {
                        files.serve(&name, &headers)
                    },
                ),
            );
        }
        routes.fallback(not_found).with_state(self.clone())
    }

    /// [`Platform::routes`], nested under `base` (for example [`BASE`]).
    ///
    /// # Panics
    ///
    /// If `base` has a [`base_defect`].
    pub fn router(&self, base: &str, api: Router<Platform<S>>) -> Router {
        if let Some(defect) = base_defect(base) {
            panic!("{defect}: {base:?}");
        }
        Router::new().nest(base, self.routes(api))
    }
}

/// Why `base` cannot be the base of a platform, if it cannot: it is a path
/// from the root, not the root itself, with no slash at the end.
pub fn base_defect(base: &str) -> Option<&'static str> {
    if !base.starts_with('/') || base == "/" || base.ends_with('/') {
        Some("the base is a path from the root with no slash at the end, like /hlin")
    } else {
        None
    }
}

/// Why the shell would refuse or partly ignore this manifest, if it would.
///
/// A wrong reference is worse than none, so refuse to start a platform whose
/// manifest has a defect, and call this in a test.
pub fn defects(manifest: &Manifest) -> Option<String> {
    let checked = hlin_manifest::validate(manifest, &manifest.platform.id);
    if let Some(defect) = &checked.document {
        return Some(format!("the manifest is malformed: {defect}"));
    }
    if !checked.rejected().is_empty() {
        return Some(format!("the shell rejects {:?}", checked.rejected()));
    }
    if !checked.unusable_routes.is_empty() {
        return Some(format!("unusable routes: {:?}", checked.unusable_routes));
    }
    if let Some(events) = &checked.unusable_events {
        return Some(format!("unusable events: {events:?}"));
    }
    if let Some(assets) = &checked.unusable_assets {
        return Some(format!("unusable assets: {assets:?}"));
    }
    None
}

/// A path of the manifest (relative to the base) as a route (from the root of
/// the subtree).
fn from_root(path: &str) -> String {
    format!("/{}", path.trim_start_matches('/'))
}

async fn serve_manifest<S: Send + 'static>(State(platform): State<Platform<S>>) -> Json<Value> {
    Json(serde_json::to_value(platform.manifest()).expect("the manifest serialises"))
}

/// Health, to anyone: `{ "status": "ok" }`.
pub async fn health() -> Json<Value> {
    Json(json!({ "status": "ok" }))
}

async fn not_found() -> StatusCode {
    StatusCode::NOT_FOUND
}

/// The event stream: `changed` for each change, to a verified viewer.
///
/// [`Platform::routes`] serves it at the manifest's `events`. Route it
/// yourself only for a second tree, such as the platform's own UI.
pub async fn events<S: Send + 'static>(
    State(platform): State<Platform<S>>,
    Viewer(_): Viewer,
) -> Response {
    // Subscribed before the response is returned, so a change between now and
    // the first poll of the stream is queued, not missed.
    let mut changed = platform.inner.told.subscribe();
    let panels: Vec<String> = platform
        .manifest()
        .panels
        .iter()
        .map(|panel| panel.key.clone())
        .collect();

    let stream = async_stream::stream! {
        loop {
            let changes = match changed.recv().await {
                Ok(change) => vec![change],
                // Which changes were missed is not known, so each panel is
                // told, with no selection: true, and enough.
                Err(broadcast::error::RecvError::Lagged(_)) => {
                    panels.iter().map(Change::panel).collect()
                }
                Err(broadcast::error::RecvError::Closed) => break,
            };
            for change in changes {
                yield Ok::<_, std::convert::Infallible>(
                    axum::response::sse::Event::default()
                        .event("changed")
                        .data(change.data().to_string()),
                );
            }
        }
    };

    // The heartbeat is required (HLIN-A-0011): without it, a connection that
    // stopped delivering looks like a quiet platform.
    axum::response::sse::Sse::new(stream)
        .keep_alive(
            axum::response::sse::KeepAlive::new()
                .interval(std::time::Duration::from_secs(15))
                .text("heartbeat"),
        )
        .into_response()
}

// -- Writes -----------------------------------------------------------------

/// A write, as a handler gets it: who asks, checked and bound to this
/// request, its idempotency key, and its body.
///
/// A handler that takes this cannot run for a request without a bound token
/// or without an acceptable `Idempotency-Key`. The first gets 401 with a body
/// that says why, the second 400. On a request that carries [`SignedIn`], the
/// person is from [`SignedIn`], and the key is still necessary.
#[derive(Debug, Clone)]
pub struct Write {
    claims: Claims,
    method: Method,
    path: String,
    key: String,
    body: Bytes,
}

impl Write {
    /// Who asks.
    pub fn claims(&self) -> &Claims {
        &self.claims
    }

    /// The idempotency key.
    pub fn key(&self) -> &str {
        &self.key
    }

    /// The body as bytes.
    pub fn body(&self) -> &[u8] {
        &self.body
    }

    /// The body as JSON of this shape, or a 400 in the words of `message`.
    pub fn json<T: DeserializeOwned>(&self, message: &str) -> Result<T, Refusal> {
        serde_json::from_slice(&self.body).map_err(|_| Refusal::bad_request(message))
    }
}

impl<S> FromRequest<S> for Write
where
    IdentityState: FromRef<S>,
    S: Send + Sync,
{
    type Rejection = Response;

    async fn from_request(request: Request, state: &S) -> Result<Self, Self::Rejection> {
        let (mut parts, body) = request.into_parts();
        // The person of the platform's own sign-in, where a middleware put
        // one; else a token bound to this request, from the shell.
        let claims = match parts.extensions.get::<SignedIn>() {
            Some(SignedIn(claims)) => claims.clone(),
            None => {
                let HlinRequestIdentity(claims) =
                    HlinRequestIdentity::from_request_parts(&mut parts, state).await?;
                claims
            }
        };

        let Some(key) = parts
            .headers
            .get(IDEMPOTENCY_KEY)
            .and_then(|value| value.to_str().ok())
        else {
            return Err(Refusal::bad_request("Writes need an Idempotency-Key").into_response());
        };
        if !idempotency::acceptable(key) {
            return Err(Refusal::bad_request(
                "An Idempotency-Key is up to 255 visible ASCII characters",
            )
            .into_response());
        }

        let body = axum::body::to_bytes(body, MAX_BODY_BYTES)
            .await
            .map_err(|_| {
                Refusal::new(StatusCode::PAYLOAD_TOO_LARGE, "That is too much to send")
                    .into_response()
            })?;

        Ok(Write {
            claims,
            method: parts.method,
            path: parts.uri.path().to_string(),
            key: key.to_string(),
            body,
        })
    }
}

/// What a write that happened answers.
#[derive(Debug, Clone)]
pub struct Reply {
    status: StatusCode,
    body: Option<Value>,
    changes: Vec<Change>,
}

impl Reply {
    /// 200, with this body.
    pub fn ok(body: impl Serialize) -> Self {
        Self::with(StatusCode::OK, body)
    }

    /// 201, with this body.
    pub fn created(body: impl Serialize) -> Self {
        Self::with(StatusCode::CREATED, body)
    }

    /// 204, with no body.
    pub fn no_content() -> Self {
        Self {
            status: StatusCode::NO_CONTENT,
            body: None,
            changes: Vec::new(),
        }
    }

    /// Announce this change, not each panel. Call it again for more than one.
    pub fn announcing(mut self, change: Change) -> Self {
        self.changes.push(change);
        self
    }

    fn with(status: StatusCode, body: impl Serialize) -> Self {
        Self {
            status,
            body: Some(serde_json::to_value(body).expect("a reply serialises")),
            changes: Vec::new(),
        }
    }

    fn into_answer(self) -> Answer {
        Answer {
            status: self.status.as_u16(),
            body: self.body,
        }
    }
}

/// A refusal that the platform decided, in its own words.
///
/// A `message` and not a code, because the module shows it to a person and
/// the shell passes it on unchanged (HLIN-A-0013, point 5). A 401 is not one
/// of these: the identity extractor answers a refused token, in words for the
/// person who debugs the deployment.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Refusal {
    /// The status.
    pub status: StatusCode,
    /// What to tell the person.
    pub message: String,
}

impl Refusal {
    /// A refusal with this status and these words.
    pub fn new(status: StatusCode, message: impl Into<String>) -> Self {
        Self {
            status,
            message: message.into(),
        }
    }

    /// 400: the request itself is wrong.
    pub fn bad_request(message: impl Into<String>) -> Self {
        Self::new(StatusCode::BAD_REQUEST, message)
    }

    /// 403: this person may not.
    pub fn forbidden(message: impl Into<String>) -> Self {
        Self::new(StatusCode::FORBIDDEN, message)
    }

    /// 404: there is no such thing.
    pub fn not_found(message: impl Into<String>) -> Self {
        Self::new(StatusCode::NOT_FOUND, message)
    }

    /// 409: allowed, but not in the state that things are in.
    pub fn conflict(message: impl Into<String>) -> Self {
        Self::new(StatusCode::CONFLICT, message)
    }
}

impl IntoResponse for Refusal {
    fn into_response(self) -> Response {
        (self.status, Json(json!({ "message": self.message }))).into_response()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_change_names_its_panel_and_only_the_selections_it_has() {
        assert_eq!(Change::panel("tasks").data(), json!({ "panel": "tasks" }));
        assert_eq!(
            Change::panel("tasks").selecting("list", "home").data(),
            json!({ "panel": "tasks", "selections": { "list": ["home"] } })
        );
    }

    #[test]
    fn a_base_is_a_path_below_the_root() {
        assert_eq!(base_defect("/hlin"), None);
        assert_eq!(base_defect("/integrations/hlin"), None);
        for wrong in ["", "/", "hlin", "/hlin/"] {
            assert!(base_defect(wrong).is_some(), "{wrong:?}");
        }
    }

    #[test]
    fn a_display_name_is_the_name_else_the_email_else_the_id() {
        let mut claims = Claims {
            iss: "hlin".to_string(),
            sub: "u-1".to_string(),
            aud: "tasks".to_string(),
            iat: 0,
            exp: 0,
            jti: "j".to_string(),
            name: None,
            email: None,
            groups: Vec::new(),
            extra: Default::default(),
        };
        assert_eq!(display_name(&claims), "u-1");
        claims.email = Some("robin@example.com".to_string());
        assert_eq!(display_name(&claims), "robin@example.com");
        claims.name = Some("Robin".to_string());
        assert_eq!(display_name(&claims), "Robin");
    }
}
