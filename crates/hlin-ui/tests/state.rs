//! What the browser believes about a surface's stream.
//!
//! These run on the host, with no browser: which parameters the shell has
//! taken, and that a frame about a panel changes nothing, because the shell
//! draws no panel (HLIN-A-0017).

use chrono::{TimeZone, Utc};
use hlin_stream::panel::PanelState;
use hlin_stream::{Frame, PanelFrame, SurfaceFrame};
use hlin_ui::SurfaceState;

fn at(seconds: i64) -> chrono::DateTime<Utc> {
    Utc.timestamp_opt(1_757_244_600 + seconds, 0).unwrap()
}

fn panel(instance: &str, generation: u64) -> Frame {
    Frame::Panel(Box::new(PanelFrame::new(
        instance,
        generation,
        PanelState::Ready,
    )))
}

#[test]
fn a_frame_about_a_panel_changes_nothing() {
    let mut state = SurfaceState::new();
    assert!(!state.apply(&panel("p1", 3)));
    assert_eq!(state.generation(), 0, "only the surface's frames count");
    assert!(state.applied());
}

#[test]
fn asking_for_new_parameters_moves_the_generation_forward_at_once() {
    let mut state = SurfaceState::new();
    state.apply(&Frame::Surface(SurfaceFrame::acknowledging(1)));

    assert_eq!(state.next_generation(), 2);
    assert!(
        !state.apply(&Frame::Surface(SurfaceFrame::acknowledging(1))),
        "the old answer is already stale"
    );
}

#[test]
fn a_generation_counted_for_the_page_is_adopted_and_never_moves_back() {
    // Every surface on screen follows one time range, numbered by one counter.
    let mut state = SurfaceState::new();

    state.adopt_generation(7);
    assert_eq!(state.generation(), 7);
    assert!(!state.applied(), "the shell has not taken 7 yet");

    state.adopt_generation(3);
    assert_eq!(state.generation(), 7, "a lower number is ignored");
}

#[test]
fn an_acknowledgement_moves_the_generation_but_not_backwards() {
    let mut state = SurfaceState::new();

    state.apply(&Frame::Surface(SurfaceFrame::acknowledging(4)));
    assert_eq!(state.generation(), 4);

    assert!(!state.apply(&Frame::Surface(SurfaceFrame::acknowledging(2))));
    assert_eq!(state.generation(), 4);
}

#[test]
fn the_picker_says_pending_until_the_shell_acknowledges() {
    let mut state = SurfaceState::new();
    assert!(
        state.applied(),
        "a surface nobody has touched is showing what was asked for"
    );

    let asked = state.next_generation();
    assert!(
        !state.applied(),
        "the moment a control moves, what is on screen answers the old question"
    );

    state.apply(&Frame::Surface(SurfaceFrame::acknowledging(asked)));
    assert!(state.applied(), "and the shell saying so is what clears it");
}

#[test]
fn a_frame_that_is_not_an_acknowledgement_does_not_pretend_to_be_one() {
    let mut state = SurfaceState::new();
    let asked = state.next_generation();

    state.apply(&Frame::Surface(SurfaceFrame {
        protocol_version: hlin_stream::PROTOCOL_VERSION,
        generation: asked,
        acknowledged: false,
    }));

    assert!(
        !state.applied(),
        "only an acknowledgement acknowledges, or a browser could report a \
         parameter change as applied that the shell never received"
    );
}

#[test]
fn losing_and_getting_back_the_stream() {
    let mut state = SurfaceState::new();
    assert!(!state.is_disconnected());

    state.on_stream_lost(at(0));
    state.on_stream_lost(at(10));
    assert!(state.is_disconnected());

    state.on_stream_restored();
    assert!(!state.is_disconnected());
}
