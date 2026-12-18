//! Hlin's frontend, in Colliery's Aurora theme.
//!
//! The same component as `frontend-demo`, with a theme stylesheet. The shell
//! draws no platform data (decision HLIN-A-0017), so a theme is colours and
//! type only: Aurora's stylesheet, then `theme.css`, which sets the shell's
//! `--hlin-*` colour roles to Aurora's tokens. The brand stylesheet still
//! comes after it.
//!
//! The one addition is Aurora's own Light / Dark / System switch, in the bar.
//! The shell sends every module the colours the switch leaves on the page.

use aurora_leptos::ThemeToggle;
use hlin_ui::Views;
use hlin_ui::app::App;
use leptos::prelude::*;

/// Aurora as a theme of the shell: Aurora's stylesheet, then the roles.
fn theme() -> String {
    format!(
        "{}\n{}",
        aurora_leptos::AURORA_CSS,
        include_str!("../theme.css")
    )
}

fn main() {
    console_error_panic_hook::set_once();
    // A view in the front end's own code, which a content component opens with
    // `{ "view": "about" }`.
    let views = Views::new().with("about", || {
        view! { <article class="demo-about"><p>"About this shell"</p></article> }
    });
    leptos::mount::mount_to_body(move || {
        view! { <App theme=theme() bar=|| view! { <ThemeToggle /> } views=views.clone() /> }
    });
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

    /// The theme sets each colour role the shell sends to a module.
    #[test]
    fn the_theme_sets_every_colour_role() {
        let theme = include_str!("../theme.css");
        for role in hlin_ui::bridge::THEME_TOKENS {
            assert!(theme.contains(&format!("{role}:")), "{role} is not set");
        }
    }
}
