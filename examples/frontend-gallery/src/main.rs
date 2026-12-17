//! Hlin's frontend, holding two themes and choosing one when the page loads.
//!
//! `?theme=aurora` puts on Colliery's Aurora theme, and offers its Light /
//! Dark / System switch in the bar. `?theme=default`, or nothing, uses the
//! shell's own defaults. The same component, the same surface, and a
//! different stylesheet.
//!
//! The shell draws no platform data (decision HLIN-A-0017), so a theme is a
//! stylesheet of colours and type, not code. HLIN-T-0127 makes one front end
//! that takes its stylesheet from configuration; until then this binary shows
//! that one component takes either.

use hlin_ui::app::App;
use leptos::prelude::*;

/// Aurora as a theme of the shell: Aurora's stylesheet, then the roles.
fn aurora() -> String {
    format!(
        "{}\n{}",
        aurora_leptos::AURORA_CSS,
        include_str!("../../frontend-aurora/theme.css")
    )
}

fn main() {
    console_error_panic_hook::set_once();

    // A view in the front end's own code, which a content component opens with
    // `{ "view": "about" }`.
    let views = hlin_ui::Views::new().with("about", || {
        view! { <article class="demo-about"><p>"About this shell"</p></article> }
    });

    // A name nobody offers is the default, so a typo in an address does not
    // give a blank page.
    if requested().as_deref() == Some("aurora") {
        leptos::logging::log!("the `aurora` theme");
        leptos::mount::mount_to_body(move || {
            view! { <App theme=aurora() bar=|| view! { <aurora_leptos::ThemeToggle /> } views=views.clone() /> }
        });
    } else {
        // The theme `index.html` restored is Aurora's choice, and this page
        // has no Aurora switch to change it back: forget it, so the shell's
        // defaults follow the system.
        if let Some(root) = web_sys::window()
            .and_then(|window| window.document())
            .and_then(|document| document.document_element())
        {
            let _ = root.remove_attribute("data-theme");
            let _ = root.remove_attribute("style");
        }
        leptos::logging::log!("the default theme");
        leptos::mount::mount_to_body(move || view! { <App views=views.clone() /> });
    }
}

/// The theme named in the address, if one is.
fn requested() -> Option<String> {
    let search = web_sys::window()?.location().search().ok()?;

    search
        .trim_start_matches('?')
        .split('&')
        .filter_map(|pair| pair.split_once('='))
        .find(|(key, _)| *key == "theme")
        .map(|(_, value)| value.to_string())
}

#[cfg(test)]
mod tests {
    /// `index.html` carries a copy of Aurora's script, because Trunk has no
    /// way to take it from the crate. A new Aurora that changes the script
    /// fails here rather than flashing the wrong theme.
    #[test]
    fn the_page_restores_the_theme_as_this_aurora_does() {
        assert!(include_str!("../index.html").contains(aurora_leptos::THEME_INIT_SCRIPT));
    }
}
