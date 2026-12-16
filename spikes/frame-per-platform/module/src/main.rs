//! Spike HLIN-T-0121: one module instance that draws several panels, each in
//! the area the shell's page gives it. The same build draws one panel that
//! fills its frame, which is the frame-per-panel baseline.
//!
//! Messages are JSON text, both ways. Shell to module: `layout` (the panels
//! and their areas, in the frame's own coordinates) and `focus` (put the
//! keyboard in a panel, at its first or last control). Module to shell:
//! `ready`, `laid`, `clicked`, `typed`, `focused`, `leave`.

use leptos::ev;
use leptos::prelude::*;
use serde::Deserialize;
use serde_json::json;
use wasm_bindgen::JsCast;
use wasm_bindgen::prelude::*;

#[derive(Clone, Debug, Deserialize, PartialEq)]
struct Area {
    id: String,
    title: String,
    x: f64,
    y: f64,
    w: f64,
    h: f64,
    #[serde(default = "four")]
    rows: usize,
}

fn four() -> usize {
    4
}

#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "kebab-case")]
enum FromShell {
    Layout { seq: u32, panels: Vec<Area> },
    Focus { panel: String, end: String },
}

fn say(value: serde_json::Value) {
    let window = web_sys::window().expect("a window");
    if let Ok(Some(parent)) = window.parent() {
        let _ = parent.post_message(&JsValue::from_str(&value.to_string()), "*");
    }
}

const STYLE: &str = "
html, body { margin: 0; height: 100%; overflow: hidden; background: transparent;
  font: 13px/1.4 system-ui, sans-serif; color: #212529; }
.panel { position: absolute; box-sizing: border-box; overflow: auto; padding: 8px;
  background: #fff; }
.edge { position: absolute; width: 1px; height: 1px; overflow: hidden; outline: none; }
.panel h2 { font-size: 13px; margin: 0 0 6px; }
.row { display: flex; gap: 6px; align-items: center; margin-bottom: 6px; }
button { font: inherit; padding: 2px 10px; }
input { font: inherit; padding: 2px 6px; width: 9em; }
ul { margin: 0; padding-left: 18px; }
";

#[component]
fn Panel(id: String, areas: RwSignal<Vec<Area>>) -> impl IntoView {
    let key = id.clone();
    let area = Memo::new(move |_| {
        areas.with(|all| all.iter().find(|area| area.id == key).cloned())
    });
    let style = move || {
        area.get()
            .map(|a| {
                format!(
                    "left:{}px;top:{}px;width:{}px;height:{}px",
                    a.x, a.y, a.w, a.h
                )
            })
            .unwrap_or_default()
    };
    let title = move || area.get().map(|a| a.title).unwrap_or_default();
    let rows = move || area.get().map(|a| a.rows).unwrap_or(4);
    let count = RwSignal::new(0u32);
    let text = RwSignal::new(String::new());

    let clicked = {
        let id = id.clone();
        move |what: &'static str| {
            count.update(|n| *n += 1);
            say(json!({ "type": "clicked", "panel": id, "what": what, "count": count.get_untracked() }));
        }
    };
    let focused = {
        let id = id.clone();
        move |what: &'static str| say(json!({ "type": "focused", "panel": id, "what": what }))
    };
    let typed = {
        let id = id.clone();
        move |event: ev::Event| {
            let value = event_target_value(&event);
            text.set(value.clone());
            say(json!({ "type": "typed", "panel": id, "value": value }));
        }
    };
    // The keyboard leaves this panel when it reaches the sentinel at either
    // end. Where it goes next is the shell's to say, because the next panel on
    // the grid may be another platform's. A sentinel and not a key handler on
    // the first and last control: which controls Tab stops at is the
    // browser's choice (WebKit skips buttons), and a sentinel is always one.
    let leave = {
        let id = id.clone();
        move |forward: bool| say(json!({ "type": "leave", "panel": id, "forward": forward }))
    };

    let (c1, c2) = (clicked.clone(), clicked.clone());
    let (f1, f2, f3) = (focused.clone(), focused.clone(), focused.clone());
    let (l1, l2) = (leave.clone(), leave.clone());
    view! {
        <div class="panel" data-panel=id.clone() style=style>
            <span class="edge" tabindex="0" on:focus=move |_| l1(false)></span>
            <h2>{title}</h2>
            <div class="row">
                <button class="minus"
                    on:click=move |_| c1("minus")
                    on:focus=move |_| f1("minus")>"−"</button>
                <span class="count">{move || count.get()}</span>
                <button class="plus" on:click=move |_| c2("plus") on:focus=move |_| f2("plus")>"+"</button>
            </div>
            <div class="row">
                <input class="text" placeholder="type here"
                    prop:value=move || text.get()
                    on:input=typed
                    on:focus=move |_| f3("input") />
            </div>
            <ul>
                {move || (0..rows()).map(|n| view! { <li>"Row " {n + 1}</li> }).collect_view()}
            </ul>
            <span class="edge" tabindex="0" on:focus=move |_| l2(true)></span>
        </div>
    }
}

#[component]
fn App() -> impl IntoView {
    let areas = RwSignal::new(Vec::<Area>::new());
    let ids = Memo::new(move |_| {
        areas.with(|all| all.iter().map(|area| area.id.clone()).collect::<Vec<_>>())
    });

    let window = web_sys::window().expect("a window");
    let listener = Closure::<dyn FnMut(web_sys::MessageEvent)>::new(
        move |event: web_sys::MessageEvent| {
            let Some(text) = event.data().as_string() else {
                return;
            };
            match serde_json::from_str::<FromShell>(&text) {
                Ok(FromShell::Layout { seq, panels }) => {
                    areas.set(panels);
                    say(json!({ "type": "laid", "seq": seq }));
                    // A frame out of view gets no animation frame, so this
                    // one may never come: it is for timing, not for state.
                    request_animation_frame(move || say(json!({ "type": "drawn", "seq": seq })));
                }
                Ok(FromShell::Focus { panel, end }) => {
                    let document = web_sys::window()
                        .and_then(|window| window.document())
                        .expect("a document");
                    // The first or the last control of the panel, sentinels apart.
                    let selector = format!(
                        "[data-panel=\"{panel}\"] :is(button, input, select, textarea, a[href], [tabindex]):not(.edge)"
                    );
                    if let Ok(found) = document.query_selector_all(&selector) {
                        let index = if end == "last" { found.length().saturating_sub(1) } else { 0 };
                        if let Some(element) = found.item(index).and_then(|node| node.dyn_into::<web_sys::HtmlElement>().ok()) {
                            let _ = element.focus();
                        }
                    }
                }
                Err(_) => {}
            }
        },
    );
    let _ = window.add_event_listener_with_callback("message", listener.as_ref().unchecked_ref());
    listener.forget();
    say(json!({ "type": "ready" }));

    view! {
        <style>{STYLE}</style>
        <For each=move || ids.get() key=|id| id.clone() children=move |id| view! { <Panel id=id areas=areas /> } />
    }
}

fn main() {
    console_error_panic_hook::set_once();
    leptos::mount::mount_to_body(App);
}
