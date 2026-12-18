//! Telling anyone who asked that a panel's data changed.
//!
//! The platform's side of the event stream (HLIN-S-0006): a held-open response
//! that names a panel key when its data moves. The shell follows it and relays
//! each `changed` to the modules that draw the panel (HLIN-A-0017, 3a), so a
//! module reads again without a timer of its own.
//!
//! This platform has one thing a viewer changes: the notes of `annotations`.
//! So it announces that panel, and only that panel, after a note is stored.
//! A note pinned outside Hlin, or in another browser, reaches every open
//! annotations panel the same way.

use std::sync::Arc;

use tokio::sync::broadcast;

/// The panel whose data this platform changes, and so reports on.
pub const ANNOTATIONS: &str = "annotations";

/// Every panel this platform reports on.
pub const REPORTED: [&str; 1] = [ANNOTATIONS];

/// How many notices a subscriber can fall behind before the oldest are dropped.
///
/// Small on purpose: a subscriber that falls behind is told that every
/// reported panel changed, which is true and cheap.
const BACKLOG: usize = 64;

/// Who to tell when a panel's data changes.
#[derive(Debug)]
pub struct Changes {
    /// The panel keys whose data has just changed.
    told: broadcast::Sender<String>,
}

impl Changes {
    /// Nobody listening yet.
    pub fn new() -> Arc<Self> {
        let (told, _) = broadcast::channel(BACKLOG);
        Arc::new(Self { told })
    }

    /// Listen for panels whose data has changed.
    pub fn subscribe(&self) -> broadcast::Receiver<String> {
        self.told.subscribe()
    }

    /// Whether anybody is listening, for the tests.
    pub fn listeners(&self) -> usize {
        self.told.receiver_count()
    }

    /// Say that the data of `panel` changed.
    ///
    /// Call it after the write, never before: a listener fast enough to read
    /// again on notice must not read the old value.
    pub fn announce(&self, panel: &str) {
        // Fails only when nobody is subscribed, which is the ordinary case for
        // a platform nobody is watching.
        let _ = self.told.send(panel.to_string());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn many_listeners_all_hear_about_it() {
        let changes = Changes::new();
        let mut listeners: Vec<_> = (0..8).map(|_| changes.subscribe()).collect();
        assert_eq!(changes.listeners(), 8);

        changes.announce(ANNOTATIONS);

        for listening in &mut listeners {
            assert_eq!(
                listening.try_recv().expect("every listener was told"),
                ANNOTATIONS
            );
        }
    }

    #[tokio::test]
    async fn nobody_listening_is_not_a_failure() {
        // The ordinary case for a platform no shell is watching.
        Changes::new().announce(ANNOTATIONS);
    }
}
