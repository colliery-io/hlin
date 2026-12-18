//! {{ title }}: the module of the panel `{{ name }}`, drawn with Aurora.
//!
//! It fetches `{{ address }}`{% if example == "chart" %} for the time range of the surface{% endif %} and draws the answer. It fetches
//! again on each `changed`, on each new context, and each `EVERY`.

use std::time::Duration;

use aurora_leptos::{Alert, COMPONENTS_CSS, Loading, {% if example == "number" %}StatTile, TOKENS_CSS{% elif example == "chart" %}Sparkline, TOKENS_CSS{% else %}TOKENS_CSS, Table{% endif %}};
use hlin_module::{Request, start};
use leptos::prelude::*;

/// How often the panel fetches again. The shell polls nothing.
const EVERY: Duration = Duration::from_secs({{ every_seconds }});

fn main() {
    start("aurora@0.6", |module| {
{%- if example == "number" %}
        let answer = module.follow::<f64>(Some(EVERY), |_| Request::get("{{ address }}"));
{%- elif example == "chart" %}
        let answer = module.follow::<Vec<f64>>(Some(EVERY), |context| {
            let range = context
                .time_range
                .map(|r| format!("from_ms={}&to_ms={}", r.from_millis, r.to_millis));
            Request::get("{{ address }}").query(range.unwrap_or_default())
        });
{%- else %}
        let answer = module.follow::<Vec<Vec<String>>>(Some(EVERY), |_| Request::get("{{ address }}"));
        let cell = |cell: String| view! { <td>{cell}</td> };
        let row = move |cells: Vec<String>| {
            view! { <tr>{cells.into_iter().map(cell).collect_view()}</tr> }
        };
{%- endif %}
        let drawn = move || match answer.get() {
            None => view! { <Loading /> }.into_any(),
            Some(Err(words)) => view! { <Alert>{words}</Alert> }.into_any(),
{%- if example == "number" %}
            Some(Ok(number)) => {
                view! { <StatTile label="{{ title }}" value=number.to_string() unit="{{ unit }}" /> }
                    .into_any()
            }
{%- elif example == "chart" %}
            Some(Ok(values)) => {
                view! { <Sparkline values fluid=true fill=true height=120.0 label="{{ title }}" /> }
                    .into_any()
            }
{%- else %}
            Some(Ok(rows)) => {
                let rows = rows.into_iter().map(row).collect_view();
                view! { <Table label="{{ title }}">{rows}</Table> }.into_any()
            }
{%- endif %}
        };
        view! { <style>{TOKENS_CSS}{COMPONENTS_CSS}</style> {drawn} }
    });
}
