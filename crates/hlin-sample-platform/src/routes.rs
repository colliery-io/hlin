//! The HTTP surface: a manifest, the routes its modules use, events and health.

use std::sync::Arc;

use axum::extract::{Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use chrono::Utc;
use hlin_manifest::envelope::Envelope;
use serde::Deserialize;

use crate::annotations::Annotations;
use crate::changes::Changes;

/// How this platform decides who is calling.
///
/// Both are strategies from [[HLIN-S-0005]] seen from the platform's side. The
/// point of supporting both is that a demo can stand them side by side: one
/// platform that Hlin reaches with no change at all, and one that verifies a
/// signed token.
#[derive(Clone)]
#[allow(clippy::large_enum_variant)]
pub enum IdentityMode {
    /// Trust a session cookie, taking its value as the principal. What a
    /// platform already behind the shared session does for free.
    Session {
        /// The cookie carrying the principal.
        cookie: String,
    },
    /// Verify the shell's signed token against its published keys. What a
    /// platform does once it has adopted the contract.
    Token {
        /// Verifies tokens from the shell that calls this platform.
        verifier: Arc<hlin_identity::Verifier>,
    },
    /// Accept anything. Development only, and refused unless explicitly asked
    /// for, so it cannot be reached by forgetting a flag.
    Open,
}

/// How this platform was started.
#[derive(Clone)]
pub struct Config {
    /// The platform's id, which is also its `platform.id`.
    pub name: String,
    /// Whether to serve the manifest that drops a panel without a major bump.
    pub breaking: bool,
    /// How callers are identified.
    pub identity: IdentityMode,
    /// Who to tell when a panel's data changes.
    pub changes: Arc<Changes>,
    /// The notes its module reads and writes as the viewer.
    pub annotations: Arc<Annotations>,
    /// Its module built with the SDK, read from disk when it started.
    pub built: crate::built::Built,
}

/// The router for a platform with this configuration.
pub fn router(config: Config) -> Router {
    // The options endpoint carries the platform name, so two instances on one
    // shell cannot collide. It is registered as a literal because the platform
    // knows its own name here, and a path parameter cannot be part of a
    // segment.
    let options_path = format!("/api/hlin/{}-clusters", config.name);
    let state = Arc::new(config);

    Router::new()
        .route(&options_path, get(cluster_options))
        .route("/.well-known/hlin.json", get(manifest))
        .route("/api/health", get(health))
        .route("/api/events", get(events))
        .route("/api/module/whoami", get(whoami))
        .route("/api/module/feed", get(feed))
        .route("/api/module/feed/{id}", get(feed_counts))
        .route(crate::annotations::PATH, get(annotations))
        .route(crate::annotations::PIN, post(annotate))
        .route("/ui/{*path}", get(crate::modules::asset))
        .with_state(state)
}

/// The manifest, served to anyone.
///
/// Deliberately not behind identity: the shell fetches it as itself, and it is
/// the same document for every viewer ([[HLIN-S-0001]] REQ-1.1).
async fn manifest(State(config): State<Arc<Config>>) -> Json<serde_json::Value> {
    let document = crate::manifest::build(&config.name, config.breaking);
    Json(serde_json::to_value(document).expect("the manifest serialises"))
}

async fn health() -> Json<serde_json::Value> {
    Json(serde_json::json!({ "status": "ok" }))
}

/// Who is asking, as this platform sees them: what its module asks over the
/// bridge to show that a request carried through the shell arrives as the
/// viewer, not as the shell and not as the module.
///
/// Under [`crate::modules::READS`], the one prefix the manifest lets modules
/// read, and behind identity like every other route here.
async fn whoami(State(config): State<Arc<Config>>, headers: HeaderMap) -> Response {
    match identify(&config, &headers) {
        Ok(caller) => Json(serde_json::json!({
            "principal": caller.principal,
            "platform": config.name,
        }))
        .into_response(),
        Err(refusal) => refusal.into_response(),
    }
}

/// A feed for this platform's module to stream through the shell
/// (see [`crate::feed`]). Behind identity like every other read here.
async fn feed(
    State(config): State<Arc<Config>>,
    headers: HeaderMap,
    Query(asked): Query<crate::feed::Asked>,
) -> Response {
    match identify(&config, &headers) {
        Ok(_) => crate::feed::stream(asked),
        Err(refusal) => refusal.into_response(),
    }
}

/// What a named feed has written, and whether its connection is open.
async fn feed_counts(
    State(config): State<Arc<Config>>,
    headers: HeaderMap,
    axum::extract::Path(id): axum::extract::Path<String>,
) -> Response {
    match identify(&config, &headers) {
        Ok(_) => crate::feed::counts(&id),
        Err(refusal) => refusal.into_response(),
    }
}

/// A window of the notes, in milliseconds, as the module asks for it.
#[derive(Debug, Deserialize)]
struct Between {
    from: Option<i64>,
    to: Option<i64>,
}

/// The notes pinned inside the window the module was told, and who is asking,
/// so a test can see the read arrived as the viewer.
async fn annotations(
    State(config): State<Arc<Config>>,
    headers: HeaderMap,
    Query(between): Query<Between>,
) -> Response {
    match identify(&config, &headers) {
        Ok(caller) => Json(serde_json::json!({
            "viewer": caller.name,
            "platform": config.name,
            "annotations": config.annotations.within(between.from, between.to),
        }))
        .into_response(),
        Err(refusal) => refusal.into_response(),
    }
}

/// Pin a note at the present moment, as whoever sent it.
///
/// Identity is checked for this request, not merely for this caller: under
/// `--auth token` the token must be bound to `POST` and this path, which is
/// what the shell mints for a module's write (HLIN-A-0013). `201` with the
/// note, or `200` with the one already pinned under the same key.
async fn annotate(
    State(config): State<Arc<Config>>,
    headers: HeaderMap,
    body: axum::body::Bytes,
) -> Response {
    let caller = match identify_write(&config, &headers, "POST", crate::annotations::PIN) {
        Ok(caller) => caller,
        Err(refusal) => return refusal.into_response(),
    };
    let Some(key) = headers
        .get("idempotency-key")
        .and_then(|value| value.to_str().ok())
        .filter(|key| !key.is_empty() && key.len() <= 255)
    else {
        return said(
            StatusCode::BAD_REQUEST,
            "Every note needs an Idempotency-Key, so a retry never pins it twice.",
        );
    };
    let Ok(pin) = serde_json::from_slice::<crate::annotations::Pin>(&body) else {
        return said(StatusCode::BAD_REQUEST, "A note is { \"text\": \"…\" }.");
    };
    let now = Utc::now().timestamp_millis();
    match config.annotations.pin(key, &caller.name, &pin.text, now) {
        Ok((note, new)) => {
            let status = if new {
                // Stored first, then announced, so a module that reads again
                // on the notice reads the new note.
                config.changes.announce(crate::changes::ANNOTATIONS);
                StatusCode::CREATED
            } else {
                StatusCode::OK
            };
            (status, Json(note)).into_response()
        }
        Err(refused) => said(StatusCode::UNPROCESSABLE_ENTITY, &refused.words()),
    }
}

/// A refusal this platform decided, in words for the person who asked.
fn said(status: StatusCode, message: &str) -> Response {
    (status, Json(serde_json::json!({ "message": message }))).into_response()
}

/// Who is asking, or a refusal.
///
/// The 401 and 403 distinction is the one platforms most often get wrong, and
/// the shell depends on it: 401 becomes `malformed` and tells an operator
/// something is misconfigured, while 403 becomes `forbidden` and tells the
/// viewer they need access ([[HLIN-S-0004]]).
struct Caller {
    principal: String,
    /// What to call them: the name the shell vouched for, else the principal.
    name: String,
}

fn identify(config: &Config, headers: &HeaderMap) -> Result<Caller, Refusal> {
    let caller = identify_inner(config, headers);
    match &caller {
        Ok(who) => tracing::debug!(principal = %who.principal, "serving"),
        Err(_) => tracing::debug!("refused a caller"),
    }
    caller
}

fn identify_inner(config: &Config, headers: &HeaderMap) -> Result<Caller, Refusal> {
    match &config.identity {
        IdentityMode::Open => Ok(Caller {
            principal: "anonymous".to_string(),
            name: "anonymous".to_string(),
        }),

        IdentityMode::Session { cookie } => {
            let jar = headers
                .get(axum::http::header::COOKIE)
                .and_then(|value| value.to_str().ok())
                .unwrap_or("");

            match cookie_value(jar, cookie) {
                // The demo's session cookie may carry `principal:group,group`;
                // only the principal is read.
                Some(principal) => Ok(Caller {
                    name: principal
                        .split_once(':')
                        .map(|(who, _)| who.to_string())
                        .unwrap_or_else(|| principal.clone()),
                    principal: principal
                        .split_once(':')
                        .map(|(who, _)| who.to_string())
                        .unwrap_or(principal),
                }),
                None => Err(refuse(StatusCode::UNAUTHORIZED, "no session")),
            }
        }

        IdentityMode::Token { verifier } => {
            let presented = headers
                .get(hlin_identity::IDENTITY_HEADER)
                .and_then(|value| value.to_str().ok())
                .unwrap_or("");

            // One call checks the signature, the issuer, the audience and the
            // expiry. There is no way to do part of that, which is the point:
            // a platform that checked only the signature would accept a token
            // minted for somebody else.
            match verifier.verify(presented, &config.name) {
                Ok(claims) => Ok(caller_from(claims)),
                Err(reason) => {
                    // A refused credential is a 401. Whether this principal may
                    // see a panel is a separate question, answered below with a
                    // 403, and conflating the two makes a broken deployment
                    // look like a permissions problem.
                    tracing::warn!(%reason, "refused an identity");
                    Err(refuse(
                        StatusCode::UNAUTHORIZED,
                        "identity was not accepted",
                    ))
                }
            }
        }
    }
}

/// Who is making this write, or a refusal.
///
/// Under `--auth token`, the token must be bound to exactly this method and
/// path: a read's token, or one minted for another write, is refused, so a
/// token that leaked from one request cannot be spent on another. The other
/// modes have no binding to check and identify a writer as they would a
/// reader.
fn identify_write(
    config: &Config,
    headers: &HeaderMap,
    method: &str,
    path: &str,
) -> Result<Caller, Refusal> {
    let IdentityMode::Token { verifier } = &config.identity else {
        return identify(config, headers);
    };
    let presented = headers
        .get(hlin_identity::IDENTITY_HEADER)
        .and_then(|value| value.to_str().ok())
        .unwrap_or("");
    match verifier.verify_request(presented, &config.name, method, path) {
        Ok(claims) => Ok(caller_from(claims)),
        Err(reason) => {
            tracing::warn!(%reason, "refused a write's identity");
            Err(refuse(
                StatusCode::UNAUTHORIZED,
                "identity was not accepted for this request",
            ))
        }
    }
}

fn caller_from(claims: hlin_identity::Claims) -> Caller {
    Caller {
        name: claims.name.clone().unwrap_or_else(|| claims.sub.clone()),
        principal: claims.sub,
    }
}

fn cookie_value(jar: &str, name: &str) -> Option<String> {
    jar.split(';')
        .filter_map(|pair| pair.trim().split_once('='))
        .find(|(key, _)| *key == name)
        .map(|(_, value)| value.to_string())
}

/// Why a caller was turned away.
///
/// Kept small and typed rather than a built response, so the decision and its
/// rendering stay separable and a handler cannot return a refusal with a status
/// that contradicts its reason.
struct Refusal {
    status: StatusCode,
    reason: &'static str,
}

impl IntoResponse for Refusal {
    fn into_response(self) -> Response {
        (
            self.status,
            Json(serde_json::json!({ "error": self.reason })),
        )
            .into_response()
    }
}

fn refuse(status: StatusCode, reason: &'static str) -> Refusal {
    Refusal { status, reason }
}

fn envelope(document: Envelope) -> Response {
    Json(serde_json::to_value(document).expect("an envelope serialises")).into_response()
}

/// The choices of `module-context`'s cluster select, as `options.v1`.
async fn cluster_options(State(config): State<Arc<Config>>, headers: HeaderMap) -> Response {
    match identify(&config, &headers) {
        Ok(_) => envelope(crate::options::cluster_options(&config.name)),
        Err(refusal) => refusal.into_response(),
    }
}

/// This platform saying which of its panels have just changed.
///
/// The whole of a platform's side of [[HLIN-S-0006]], and deliberately small: a
/// held-open response that names a panel key when one of them moves. It carries
/// no data, because a frame is a property of a panel *and* who is asking *and*
/// what they selected, and this platform knows only the first of those.
///
/// Behind identity like every other route here. A stream that says which panels are
/// changing is a stream that says something about this platform's traffic, and
/// there is no reason for it to be the one thing readable by anybody.
async fn events(State(config): State<Arc<Config>>, headers: HeaderMap) -> Response {
    if let Err(refusal) = identify(&config, &headers) {
        return refusal.into_response();
    }

    // Subscribed before the response is returned, so a change between now and
    // the first poll of the stream is queued rather than missed.
    let mut changed = config.changes.subscribe();

    let stream = async_stream::stream! {
        loop {
            match changed.recv().await {
                Ok(panel) => {
                    yield Ok::<_, std::convert::Infallible>(
                        axum::response::sse::Event::default()
                            .event("changed")
                            .data(serde_json::json!({ "panel": panel }).to_string()),
                    );
                }
                // A subscriber that fell behind has missed some notices.
                Err(tokio::sync::broadcast::error::RecvError::Lagged(missed)) => {
                    // Everything this platform reports on, because which
                    // notices were missed is exactly what is not known. Telling
                    // the shell about all of them is both true and cheap: a
                    // module reads again, and nothing else happens.
                    tracing::debug!(missed, "a subscriber fell behind");
                    for panel in crate::changes::REPORTED {
                        yield Ok(axum::response::sse::Event::default()
                            .event("changed")
                            .data(serde_json::json!({ "panel": panel }).to_string()));
                    }
                }
                Err(tokio::sync::broadcast::error::RecvError::Closed) => break,
            }
        }
    };

    // The heartbeat is required, not a nicety (HLIN-S-0006). A connection can
    // stop delivering without closing — a NAT table forgets it, a proxy drops
    // what looks idle — and nothing announces that. Without this the shell would
    // hold a socket it believes is live while its modules hear nothing.
    axum::response::sse::Sse::new(stream)
        .keep_alive(
            axum::response::sse::KeepAlive::new()
                .interval(std::time::Duration::from_secs(15))
                .text("heartbeat"),
        )
        .into_response()
}
