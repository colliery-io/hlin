//! What the browser believes about a surface's stream.
//!
//! Deliberately free of the DOM and of Leptos. Which parameters the shell has
//! taken, and whether the stream is lost, are ordinary functions here, tested
//! on the host.
//!
//! The shell draws no platform data (decision HLIN-A-0017), so nothing here
//! holds a panel. A module draws its panel and says how it is over the bridge
//! (`frame`). The stream still sends a frame for each panel until HLIN-T-0125
//! stops them; this state ignores them.

use chrono::{DateTime, Utc};
use hlin_stream::Frame;

/// The browser's view of one surface's stream.
#[derive(Debug, Clone, Default)]
pub struct SurfaceState {
    generation: u64,
    /// The newest generation the shell has said it received.
    acknowledged: u64,
    /// When the stream was lost, if it is currently lost.
    lost_at: Option<DateTime<Utc>>,
}

impl SurfaceState {
    /// A surface with no stream yet.
    pub fn new() -> Self {
        Self::default()
    }

    /// The generation the browser believes is in force.
    pub fn generation(&self) -> u64 {
        self.generation
    }

    /// Whether the stream is currently lost.
    pub fn is_disconnected(&self) -> bool {
        self.lost_at.is_some()
    }

    /// Whether the shell has taken the parameters the viewer last set.
    ///
    /// The browser moves its own generation forward the instant a control
    /// moves, and the shell acknowledges on its own schedule, so the gap
    /// between the two is exactly the interval where a person is looking at an
    /// answer to their previous question. Saying so beats leaving them to
    /// wonder whether the picker did anything.
    pub fn applied(&self) -> bool {
        self.acknowledged >= self.generation
    }

    /// Take a frame. Returns whether it changed anything.
    ///
    /// Only a frame about the surface does. A frame from a generation the
    /// browser has moved past is dropped. A frame about a panel is ignored:
    /// the shell draws no panel. `changed` is news for the modules, which the
    /// page gives to the frames.
    pub fn apply(&mut self, frame: &Frame) -> bool {
        match frame {
            Frame::Surface(surface) => {
                if surface.generation < self.generation {
                    return false;
                }
                if surface.acknowledged {
                    self.acknowledged = self.acknowledged.max(surface.generation);
                }
                self.generation = surface.generation;
                true
            }
            Frame::Panel(_) | Frame::Changed(_) => false,
        }
    }

    /// The browser is about to ask for new parameters.
    ///
    /// Returns the generation to send. Incrementing locally means the bar
    /// shows "applying" at once, before the shell has acknowledged anything.
    pub fn next_generation(&mut self) -> u64 {
        self.generation += 1;
        self.generation
    }

    /// The browser is about to ask for new parameters, under a generation
    /// counted for the whole page rather than by this surface.
    ///
    /// Every surface on screen follows one time range, so one counter numbers
    /// the asks and each surface adopts the number. A number behind this
    /// surface's own is ignored: generations only move forward.
    pub fn adopt_generation(&mut self, generation: u64) {
        self.generation = self.generation.max(generation);
    }

    /// The stream went away.
    pub fn on_stream_lost(&mut self, now: DateTime<Utc>) {
        if self.lost_at.is_none() {
            self.lost_at = Some(now);
        }
    }

    /// The stream came back.
    pub fn on_stream_restored(&mut self) {
        self.lost_at = None;
    }
}
