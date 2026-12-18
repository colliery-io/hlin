//! Hlin's frontend, with no theme.
//!
//! The whole of a Hlin front end: mount the app. Everything — the picker, the
//! grid, the stream, the time controls, the module frames — is `hlin-ui`. The
//! shell draws no platform data (decision HLIN-A-0017), and with no theme
//! stylesheet its own defaults give each colour, light and dark.
//!
//! It also registers one view in code, `about`, which a content component on a
//! surface opens with `{ "view": "about" }`.

use hlin_ui::Views;
use hlin_ui::app::App;
use leptos::prelude::*;

fn main() {
    console_error_panic_hook::set_once();
    let views = Views::new().with("about", || {
        view! {
            <article class="demo-about">
                <h2>"About this shell"</h2>
                <p>"A view written in the front end's own code, opened in a content component."</p>
            </article>
        }
    });
    leptos::mount::mount_to_body(move || view! { <App views=views.clone() /> });
}
