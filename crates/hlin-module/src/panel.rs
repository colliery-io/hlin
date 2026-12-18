//! What a simple panel needs: fetch an address of the platform, read the
//! answer as JSON, and fetch again when the answer can be old.
//!
//! The shell polls no data (HLIN-A-0017, point 3a). It relays `changed` from
//! the event stream of the platform, and it sends a new context when the time
//! range or a parameter changes. A panel must fetch again on each of these,
//! and on a timer of its own when the platform has no event stream or the
//! panel must not miss a change. [`Module::follow`] does all three.

use std::time::Duration;

use hlin_bridge::{Context, Refusal};
use leptos::prelude::*;
use serde::de::DeserializeOwned;

use crate::{BridgeError, Module, Refused, Reply, Request};

impl Module {
    /// A number that goes up each time the panel must fetch again: a new
    /// context, a `changed` for this panel, and each `every` while the panel
    /// is visible. `None` (or zero) sets no timer.
    ///
    /// A tick while the panel is hidden is skipped. The next tick after the
    /// panel is visible again fetches.
    pub fn refresh(&self, every: Option<Duration>) -> Signal<u64> {
        let ticks = ArcRwSignal::new(0_u64);
        if let Some(period) = every.filter(|period| !period.is_zero()) {
            let (ticks, visible) = (ticks.clone(), self.inner.visible.clone());
            self.inner.host.every(
                period,
                Box::new(move || {
                    if visible.get_untracked() {
                        ticks.update(|ticks| *ticks += 1);
                    }
                }),
            );
        }
        let context = self.inner.context.clone();
        let changed = self.inner.own_changes.clone();
        Signal::derive(move || {
            context.with(|context| context.generation) + changed.get() + ticks.get()
        })
    }

    /// Sends a request and reads a successful answer as JSON. Anything else
    /// is an `Err` with words for a person: the platform's own `message`
    /// when it sent one.
    pub async fn fetch_json<T: DeserializeOwned>(&self, request: Request) -> Result<T, String> {
        json_or_words(self.fetch(request).await)
    }

    /// The answer of `request`, fetched again each time [`Module::refresh`]
    /// says so. `request` gets the current context, so a panel can ask for
    /// the time range of the surface or a parameter.
    ///
    /// Call it once, when the panel is drawn. The resource is `None` until the
    /// first answer.
    pub fn follow<T>(
        &self,
        every: Option<Duration>,
        request: impl Fn(&Context) -> Request + 'static,
    ) -> LocalResource<Result<T, String>>
    where
        T: DeserializeOwned + 'static,
    {
        let refresh = self.refresh(every);
        let context = self.context();
        let module = self.clone();
        LocalResource::new(move || {
            refresh.track();
            let request = context.with(&request);
            let module = module.clone();
            async move { module.fetch_json(request).await }
        })
    }
}

/// A successful answer as JSON, or what to tell the person.
pub(crate) fn json_or_words<T: DeserializeOwned>(
    reply: Result<Reply, BridgeError>,
) -> Result<T, String> {
    match reply {
        Ok(Reply::Answered(answer)) if answer.is_success() => answer
            .json()
            .map_err(|_| "The answer of the platform could not be read.".to_string()),
        Ok(Reply::Answered(answer)) => {
            #[derive(serde::Deserialize)]
            struct Message {
                message: String,
            }
            match answer.json::<Message>() {
                Ok(said) if !said.message.trim().is_empty() => Err(said.message),
                _ => Err(format!("The platform said no (status {}).", answer.status)),
            }
        }
        Ok(Reply::Refused(refused)) => Err(shell_words(&refused)),
        Err(_) => Err("The panel closed before the platform answered.".to_string()),
    }
}

/// What to say when the shell, not the platform, refused. The `reason` of
/// the shell is for a developer, so it is not shown.
pub fn shell_words(refused: &Refused) -> String {
    match refused.refusal {
        Refusal::ReadOnly => "This surface is read-only, so nothing is sent.",
        Refusal::NotSignedIn => "You are signed out. Sign in again to continue.",
        Refusal::Unreachable | Refusal::Timeout => {
            "The platform could not be reached. Try again soon."
        }
        Refusal::TooMany => "Too many requests at once. Try again soon.",
        Refusal::TooLarge => "That is too much to send.",
        _ => "Hlin did not send this to the platform.",
    }
    .to_string()
}
