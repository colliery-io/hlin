//! Service status: the module of the panel `status`, drawn with Aurora.
//!
//! It fetches `/api/status/uptime` and draws the answer. It fetches
//! again on each `changed`, on each new context, and each `EVERY`.

use std::time::Duration;

use aurora_leptos::{Alert, COMPONENTS_CSS, Loading, StatTile, TOKENS_CSS};
use hlin_module::{Request, start};
use leptos::prelude::*;

/// How often the panel fetches again. The shell polls nothing.
const EVERY: Duration = Duration::from_secs(60);

fn main() {
    start("aurora@0.6", |module| {
        let answer = module.follow::<f64>(Some(EVERY), |_| Request::get("/api/status/uptime"));
        let drawn = move || match answer.get() {
            None => view! { <Loading /> }.into_any(),
            Some(Err(words)) => view! { <Alert>{words}</Alert> }.into_any(),
            Some(Ok(number)) => {
                view! { <StatTile label="Service status" value=number.to_string() unit="%" /> }
                    .into_any()
            }
        };
        view! { <style>{TOKENS_CSS}{COMPONENTS_CSS}</style> {drawn} }
    });
}
