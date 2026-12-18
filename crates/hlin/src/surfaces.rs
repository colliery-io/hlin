//! The surfaces currently being served.
//!
//! One per layout, whoever is looking. A surface follows the platforms whose
//! panels its layout holds and passes their `changed` news to the browsers
//! watching it; it fetches nothing as a viewer (decision HLIN-A-0017), so two
//! people on one layout hear the same news and share one surface. Whether a
//! person may see the layout is checked each time they subscribe.
//!
//! What a viewer chose — the time range and each panel's selections — is not
//! here. The page holds it, saves it with the layout where the viewer may
//! write, and sends it to each module as `context`. An anonymous viewer's
//! choices stay in their page (decision HLIN-A-0012).

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use tokio::sync::Mutex;

use crate::server::AppState;
use crate::stream::live::LiveSurface;

/// Every surface this shell is currently serving.
#[derive(Default)]
pub struct Surfaces {
    live: Mutex<BTreeMap<String, Arc<LiveSurface>>>,
}

impl Surfaces {
    /// An empty set.
    pub fn new() -> Self {
        Self::default()
    }

    /// The surface for this layout, starting it if it is not already running,
    /// where this person may see the layout.
    pub async fn for_surface(
        self: &Arc<Self>,
        surface_id: &str,
        principal: &hlin_identity::Principal,
        state: &AppState,
    ) -> Result<Arc<LiveSurface>, String> {
        // Read before the lock: it touches the store and the registry, and it
        // is also the check that this person may see the layout, made for
        // every subscriber rather than only for the first.
        let platforms = self.platforms_for(surface_id, principal, state).await?;

        // The lock is held from the miss to the insert, so two requests that
        // arrive together cannot both build a surface. The second would win
        // the map, and the first would go on running with a browser attached
        // that the shell can no longer reach.
        let mut live = self.live.lock().await;

        if let Some(existing) = live.get(surface_id) {
            return Ok(existing.clone());
        }

        let running = LiveSurface::new(
            platforms,
            state.registry.clone(),
            state.stream_client.clone(),
            state.streams.clone(),
        );

        // The driver is given a way home so it can take itself out of this map
        // when nobody is left watching. `Weak`, because this map holds the
        // surface: an `Arc` both ways is a cycle that frees neither.
        tokio::spawn(
            running
                .clone()
                .run(Arc::downgrade(self), surface_id.to_string()),
        );

        live.insert(surface_id.to_string(), running.clone());
        Ok(running)
    }

    /// Stop serving one surface, if it is still unwatched when the lock is
    /// taken.
    ///
    /// Called by a driver that has gone the idle grace without a subscriber.
    /// The check is made again here, under the same lock `for_surface` takes,
    /// because a browser can subscribe between the driver deciding to stop and
    /// this acquiring the lock.
    ///
    /// Returns whether the driver should stop.
    pub async fn release(&self, key: &str, running: &Arc<LiveSurface>) -> bool {
        let mut live = self.live.lock().await;

        let Some(held) = live.get(key) else {
            // Already gone — a layout write dropped it.
            return true;
        };

        if !Arc::ptr_eq(held, running) {
            // The map holds a different surface under this key now. This
            // driver is the old one and should stop without touching it.
            return true;
        }

        if running.viewers() > 0 {
            return false;
        }

        live.remove(key);
        true
    }

    /// Bring the running surface of this layout into line with what was just
    /// written: follow the platforms it holds now.
    ///
    /// Returns how many surfaces were reconciled: one where the layout is
    /// being watched, none where it is not.
    pub async fn reconcile(
        &self,
        surface_id: &str,
        principal: &hlin_identity::Principal,
        state: &AppState,
    ) -> usize {
        let platforms = match self.platforms_for(surface_id, principal, state).await {
            Ok(platforms) => platforms,
            Err(reason) => {
                // The layout is gone or no longer visible. Dropping is right.
                tracing::debug!(surface = surface_id, %reason, "cannot reconcile; dropping instead");
                return self.forget(surface_id).await;
            }
        };

        let running = self.live.lock().await.get(surface_id).cloned();
        match running {
            Some(surface) => {
                surface.set_platforms(platforms);
                1
            }
            None => 0,
        }
    }

    /// Stop serving the surface of this layout.
    ///
    /// Called when the layout is deleted. Returns how many were dropped.
    pub async fn forget(&self, surface_id: &str) -> usize {
        usize::from(self.live.lock().await.remove(surface_id).is_some())
    }

    /// The platforms whose modules a surface holds.
    ///
    /// A surface id is a layout id, with one exception: `all` is every
    /// platform that offers a panel, which is what the walkthrough and a
    /// `curl` of the stream use to hear every platform without composing
    /// anything first.
    ///
    /// A panel counts unless its platform offers it with no module: a panel
    /// the platform no longer offers, or whose platform the shell has not
    /// read yet, may have a module once it has, and its platform's return is
    /// exactly the news it needs.
    async fn platforms_for(
        &self,
        surface_id: &str,
        principal: &hlin_identity::Principal,
        state: &AppState,
    ) -> Result<BTreeSet<String>, String> {
        if surface_id == "all" {
            let views = state.registry.views().await;
            return Ok(views
                .values()
                .filter(|view| {
                    view.accepted_panels()
                        .iter()
                        .any(|panel| panel.ui.is_some())
                })
                .map(|view| view.config.id.clone())
                .collect());
        }

        let id = uuid::Uuid::parse_str(surface_id)
            .map_err(|_| format!("no surface named `{surface_id}`"))?;

        let layout = state
            .store
            .layout(id)
            .await
            .map_err(|error| error.to_string())?
            .ok_or_else(|| format!("no layout `{surface_id}`"))?;

        if !layout.is_visible_to(&principal.sub, state.config.read_only()) {
            return Err(format!("layout `{surface_id}` is not visible"));
        }

        let views = state.registry.views().await;
        Ok(layout
            .panels()
            .filter(|panel| {
                views
                    .get(&panel.platform_id)
                    .and_then(|view| {
                        view.accepted_panels()
                            .into_iter()
                            .find(|declared| declared.key == panel.panel_key)
                            .map(|declared| declared.ui.is_some())
                    })
                    .unwrap_or(true)
            })
            .map(|panel| panel.platform_id.clone())
            .collect())
    }

    /// Whether this layout, as this person sees it, holds a module of this
    /// platform: the condition for relaying a `changed` from its page.
    ///
    /// Asked of the layout rather than of a running surface, because the page
    /// can post before its stream has opened, and a change must not be lost to
    /// that race.
    pub async fn holds_module(
        &self,
        surface_id: &str,
        principal: &hlin_identity::Principal,
        state: &AppState,
        platform_id: &str,
    ) -> Result<bool, String> {
        let platforms = self.platforms_for(surface_id, principal, state).await?;
        Ok(platforms.contains(platform_id))
    }
}
