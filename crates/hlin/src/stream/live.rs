//! One surface being served: the platforms on its layout, and the `changed`
//! news about them.
//!
//! The shell draws no platform data (decision HLIN-A-0017), so a surface
//! fetches nothing. What it still does (point 3a):
//!
//! - follows the event stream of each platform with a panel on the layout,
//!   and passes each event to the browser as `changed`;
//! - passes on a module's `changed` after a write, from any page this shell
//!   serves;
//! - when a platform's event stream connects again after ending, says
//!   `changed` for every panel the platform offers, so a module that could not
//!   reach its platform meanwhile fetches again, and one given up on as
//!   unreachable is mounted again (HLIN-S-0007, *Panel states*).
//!
//! It keeps no timer for data. A module whose platform has no event stream
//! fetches again on its own schedule.

use std::collections::BTreeSet;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Weak};
use std::time::Duration as StdDuration;

use tokio::sync::broadcast;

use super::events::Changed;
use super::streams::{Credential, Listening, Streams};
use crate::registry::Registry;
use hlin_stream::{ChangeOrigin, ChangedFrame, Frame};

/// How long a surface keeps running after its last viewer leaves.
///
/// Not zero, because a browser that reconnects — an `EventSource` recovering
/// from a dropped connection, a laptop waking — should find its surface still
/// following its platforms. Not long, because every second of it holds event
/// streams open for nobody.
const IDLE_GRACE: StdDuration = StdDuration::from_secs(30);

/// How often the driver passes on what it has heard.
///
/// Events and module changes wait in channels until then, so this is the most
/// a `changed` is delayed. It is not a poll: nothing is fetched on it.
const BEAT: StdDuration = StdDuration::from_millis(100);

/// How many beats between the slower checks: whether anyone is watching, and
/// whether a platform on the layout can now be followed.
const BEATS_PER_CHECK: u32 = 10;

/// How many frames a slow browser may fall behind before it misses some.
///
/// A browser that misses a `changed` is one refetch behind, so a short buffer
/// costs little.
const BUFFERED: usize = 256;

/// One surface being served.
///
/// One for each layout, whoever is looking: nothing here is fetched as a
/// viewer, so two people on one layout hear the same news. Whether a person
/// may see the layout is checked when they subscribe.
pub struct LiveSurface {
    frames: broadcast::Sender<Frame>,
    registry: Arc<Registry>,
    /// The client for connections meant to stay open.
    ///
    /// Not the shell's ordinary client, because that one carries the upstream
    /// timeout, which applies to the whole exchange including the body — so a
    /// held-open response is killed the moment it outlives it.
    stream_client: reqwest::Client,

    /// Every event stream the shell holds, shared across surfaces.
    streams: Arc<Streams>,

    /// The platforms with a panel on this surface's layout.
    platforms: std::sync::Mutex<BTreeSet<String>>,

    /// The layout was written, so which platforms to follow may have changed.
    refollow: AtomicBool,
}

impl LiveSurface {
    /// Start serving a surface whose layout holds panels of these platforms.
    pub fn new(
        platforms: BTreeSet<String>,
        registry: Arc<Registry>,
        stream_client: reqwest::Client,
        streams: Arc<Streams>,
    ) -> Arc<Self> {
        let (frames, _) = broadcast::channel(BUFFERED);
        Arc::new(Self {
            frames,
            registry,
            stream_client,
            streams,
            platforms: std::sync::Mutex::new(platforms),
            refollow: AtomicBool::new(false),
        })
    }

    /// Whether this surface's layout holds a panel of this platform.
    pub fn shows(&self, platform_id: &str) -> bool {
        self.platforms
            .lock()
            .map(|platforms| platforms.contains(platform_id))
            .unwrap_or(false)
    }

    /// The platforms this surface's layout holds panels of.
    pub fn platforms(&self) -> BTreeSet<String> {
        self.platforms
            .lock()
            .map(|platforms| platforms.clone())
            .unwrap_or_default()
    }

    /// The frame that tells this surface's browser a platform changed, where
    /// its layout holds a panel of that platform.
    fn changed_frame(
        &self,
        platform_id: &str,
        changed: &Changed,
        from: ChangeOrigin,
        page: Option<String>,
    ) -> Option<Frame> {
        self.shows(platform_id).then(|| {
            Frame::Changed(ChangedFrame {
                protocol_version: hlin_stream::PROTOCOL_VERSION,
                platform: platform_id.to_string(),
                panel: changed.panel.clone(),
                selections: changed.selections.clone(),
                from,
                page,
            })
        })
    }

    /// A change naming every panel the platform offers, and no selections, so
    /// every instance of each: what a platform that went away and came back
    /// might have changed.
    async fn every_panel_of(&self, platform_id: &str) -> Vec<Changed> {
        let views = self.registry.views().await;
        views
            .get(platform_id)
            .map(|view| {
                view.accepted_panels()
                    .iter()
                    .map(|panel| Changed {
                        panel: panel.key.clone(),
                        selections: Default::default(),
                    })
                    .collect()
            })
            .unwrap_or_default()
    }

    /// Subscribe to this surface's frames.
    pub fn subscribe(&self) -> broadcast::Receiver<Frame> {
        self.frames.subscribe()
    }

    /// How many browsers are attached.
    ///
    /// The broadcast sender already counts them, which is what makes stopping
    /// an unwatched surface cheap: no separate bookkeeping to get wrong.
    pub fn viewers(&self) -> usize {
        self.frames.receiver_count()
    }

    /// The layout was written; follow the platforms it now holds.
    pub fn set_platforms(&self, platforms: BTreeSet<String>) {
        if let Ok(mut held) = self.platforms.lock() {
            *held = platforms;
        }
        // The driver takes up the new set on its next beat.
        self.refollow.store(true, Ordering::Relaxed);
    }

    /// The platforms on the layout whose event stream the shell can follow
    /// now, each with where and how to subscribe.
    ///
    /// A platform that declares no stream, or whose credential strategy can
    /// only speak for a person, is not followed. Its modules fetch again on
    /// their own schedule.
    async fn followable(&self) -> Vec<(String, String, Credential)> {
        let wanted = self.platforms();
        if wanted.is_empty() {
            return Vec::new();
        }

        let views = self.registry.views().await;
        let mut followable = Vec::new();

        for platform_id in wanted {
            let Some(view) = views.get(&platform_id) else {
                continue;
            };
            let Some(path) = view.manifest.as_ref().and_then(|m| m.events.clone()) else {
                continue;
            };

            // The shell subscribes as itself: the stream is per platform and
            // carries no data, so nothing in it could be one viewer's. A
            // strategy that can only speak for a person — `forward-session` —
            // fails here. Asked once here to find that out, and again for
            // every attempt to subscribe, because the answer can expire
            // ([[HLIN-T-0092]]).
            let shell = super::events::shell_itself();
            if view.credentialer.headers(&shell).is_err() {
                continue;
            }
            let credential: Credential = {
                let credentialer = view.credentialer.clone();
                Arc::new(move || credentialer.headers(&shell))
            };

            let url = format!(
                "{}/{}",
                view.config.base_url.trim_end_matches('/'),
                path.trim_start_matches('/')
            );
            followable.push((platform_id, url, credential));
        }

        followable
    }

    /// Take an interest in the event stream of every platform on this surface
    /// that offers one.
    ///
    /// The connections themselves belong to [`Streams`], shared by every
    /// surface: this only holds the handles that keep them open. A surface that
    /// ends drops them, and the last one to drop closes the connection.
    async fn follow_platforms(&self) -> Vec<Listening> {
        let mut listening = Vec::new();
        for (platform_id, url, credential) in self.followable().await {
            listening.push(
                self.streams
                    .listen(&platform_id, &url, credential, self.stream_client.clone())
                    .await,
            );
        }
        listening
    }

    /// Whether a platform on the layout can be followed now and is not.
    ///
    /// A platform whose manifest the shell had not read when the surface
    /// started is followed once it has. One that cannot be followed any more
    /// keeps its handle: its stream ends and is tried again on its own
    /// schedule, which is how its return is noticed.
    async fn missing_any(&self, listening: &[Listening]) -> bool {
        let followed: BTreeSet<&str> = listening
            .iter()
            .map(|held| held.platform_id.as_str())
            .collect();
        self.followable()
            .await
            .iter()
            .any(|(platform_id, _, _)| !followed.contains(platform_id.as_str()))
    }

    /// Run until nobody is watching.
    ///
    /// `home` and `key` are how this takes itself out of
    /// [`crate::surfaces::Surfaces`] when the last browser goes.
    pub async fn run(self: Arc<Self>, home: Weak<crate::surfaces::Surfaces>, key: String) {
        let mut ticker = tokio::time::interval(BEAT);
        let mut beats = 0u32;

        // Holding these is what keeps those connections open; when this driver
        // returns they drop, and the last surface to drop one closes it.
        let mut listening = self.follow_platforms().await;

        // Every module change on this shell, from any surface's page. Taken
        // before the first beat so nothing relayed from here on is missed.
        let mut relayed = self.streams.relayed();

        // When the last viewer left, or `None` while somebody is watching.
        //
        // A surface begins with nobody attached — the stream handler subscribes
        // just after `for_surface` returns — so this starts set, and a surface
        // that is never subscribed to stops on its own.
        let mut unwatched_since: Option<std::time::Instant> = Some(std::time::Instant::now());

        loop {
            ticker.tick().await;

            // The layout was written: follow what it holds now. The old
            // handles drop after the new ones are taken, so a platform on both
            // keeps its one connection throughout.
            if self.refollow.swap(false, Ordering::Relaxed) {
                listening = self.follow_platforms().await;
            }

            let mut told = Vec::new();

            // Platforms whose stream came back since the last beat.
            let mut returned = Vec::new();

            // What the platforms said since the last beat. Drained rather than
            // awaited: an event only moves a moment, so there is nothing to
            // wait for.
            for held in &mut listening {
                if held.returned.has_changed().unwrap_or(false) {
                    held.returned.borrow_and_update();
                    returned.push(held.platform_id.clone());
                }

                loop {
                    match held.events.try_recv() {
                        Ok(changed) => told.extend(self.changed_frame(
                            &held.platform_id,
                            &changed,
                            ChangeOrigin::Platform,
                            None,
                        )),
                        // Behind by more than the buffer holds. Nothing to
                        // catch up on: the missed events said panels
                        // changed, and the ones still here say so too.
                        Err(broadcast::error::TryRecvError::Lagged(missed)) => {
                            tracing::debug!(missed, "a surface fell behind a platform's events");
                        }
                        Err(_) => break,
                    }
                }
            }

            // A platform whose stream came back was away, and may have
            // changed anything meanwhile with nobody hearing: every panel of
            // it counts as changed. Its modules fetch again, and one given up
            // on as unreachable is mounted again, without anyone having to
            // ask (HLIN-S-0007, *Panel states*).
            for platform_id in returned {
                tracing::info!(
                    platform = platform_id,
                    "events are back; telling its panels they may have changed"
                );
                for changed in self.every_panel_of(&platform_id).await {
                    told.extend(self.changed_frame(
                        &platform_id,
                        &changed,
                        ChangeOrigin::Platform,
                        None,
                    ));
                }
            }

            // What modules said, on this surface's page or anyone else's. It
            // reaches this browser's modules of that platform, whoever wrote.
            loop {
                match relayed.try_recv() {
                    Ok(heard) => told.extend(self.changed_frame(
                        &heard.platform_id,
                        &heard.changed,
                        ChangeOrigin::Module,
                        heard.page,
                    )),
                    Err(broadcast::error::TryRecvError::Lagged(missed)) => {
                        tracing::debug!(missed, "a surface fell behind modules' changes");
                    }
                    Err(_) => break,
                }
            }

            for frame in told {
                let _ = self.frames.send(frame);
            }

            beats += 1;
            if beats < BEATS_PER_CHECK {
                continue;
            }
            beats = 0;

            if self.missing_any(&listening).await {
                listening = self.follow_platforms().await;
            }

            // Whether anyone is still watching.
            if self.viewers() > 0 {
                unwatched_since = None;
                continue;
            }

            let idle_for = unwatched_since
                .get_or_insert_with(std::time::Instant::now)
                .elapsed();
            if idle_for < IDLE_GRACE {
                continue;
            }

            let Some(home) = home.upgrade() else {
                // The shell is shutting down.
                return;
            };

            if home.release(&key, &self).await {
                tracing::debug!(
                    surface = key,
                    seconds = idle_for.as_secs(),
                    "stopped a surface nobody was watching"
                );
                return;
            }

            // Somebody subscribed between the check and the lock.
            unwatched_since = None;
        }
    }
}
