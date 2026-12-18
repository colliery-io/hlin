//! Listening to the shell.
//!
//! Server-sent events in, frames out, plus the one thing the browser must
//! decide for itself: that the shell has gone away.
//!
//! The stream carries `changed` only (decision HLIN-A-0017). The time range
//! and the selections are the page's: it sends them to its modules itself, and
//! the shell is not told.

use wasm_bindgen::prelude::*;
use web_sys::{EventSource, MessageEvent};

use hlin_stream::{ChangedFrame, Frame};

/// Open a stream and call `on_frame` for everything that arrives.
///
/// `on_lost` fires when the connection drops. The `EventSource` reconnects by
/// itself, and there is no state to resend: a `changed` missed while it was
/// away is one refetch a module did not make, and a platform's return is said
/// again for every panel. Nothing here tries to repair anything.
pub fn open(
    url: &str,
    on_frame: impl Fn(Frame) + 'static,
    on_lost: impl Fn() + 'static,
    on_open: impl Fn() + 'static,
) -> Result<EventSource, JsValue> {
    let source = EventSource::new(url)?;
    let deliver = std::rc::Rc::new(on_frame);

    // A platform whose modules are on this surface changed something, said
    // by its event stream or by one of its modules anywhere this shell serves.
    let changed_handler = Closure::<dyn Fn(MessageEvent)>::new({
        let deliver = deliver.clone();
        move |event: MessageEvent| {
            let Some(text) = event.data().as_string() else {
                return;
            };
            if let Ok(frame) = serde_json::from_str::<ChangedFrame>(&text) {
                deliver(Frame::Changed(frame));
            }
        }
    });
    source.add_event_listener_with_callback("changed", changed_handler.as_ref().unchecked_ref())?;
    changed_handler.forget();

    let error_handler = Closure::<dyn Fn(JsValue)>::new(move |_| on_lost());
    source.set_onerror(Some(error_handler.as_ref().unchecked_ref()));
    error_handler.forget();

    let open_handler = Closure::<dyn Fn(JsValue)>::new(move |_| on_open());
    source.set_onopen(Some(open_handler.as_ref().unchecked_ref()));
    open_handler.forget();

    Ok(source)
}
