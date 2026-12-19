//! Hlin's one front end (HLIN-A-0017, point 7).
//!
//! The whole of it: mount the app. Everything — the bar with its light, dark
//! and system switch, the grid, the pages, the module frames — is `hlin-ui`.
//! The image ships this front end, and an operator changes it with
//! configuration only: `brand.theme` and `brand.stylesheet` set the colours,
//! `brand.name`, `brand.logo` and `brand.favicon` the name, and
//! `default_surface` the shell at `/`. Nobody rebuilds it to rebrand it.

use hlin_ui::app::App;
use leptos::prelude::*;

fn main() {
    console_error_panic_hook::set_once();
    leptos::mount::mount_to_body(|| view! { <App /> });
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    /// `index.html` carries a copy of the script that puts the stored light or
    /// dark choice on the page before the first paint, because Trunk has no
    /// way to take it from the crate. A change to the switch that changes the
    /// script fails here rather than flashing the wrong scheme.
    #[test]
    fn the_page_restores_the_scheme_as_the_switch_stores_it() {
        assert!(include_str!("../index.html").contains(hlin_ui::scheme::INIT_SCRIPT));
    }

    /// The theme the image ships: Aurora's own stylesheet, then the roles.
    fn aurora() -> String {
        format!(
            "/* Generated: do not edit. Aurora's stylesheet, from the crate\n \
             * colliery-io-aurora (Apache-2.0, https://github.com/colliery-io/aurora),\n \
             * then themes/aurora-roles.css. To write it again:\n \
             * HLIN_WRITE_THEMES=1 cargo test -p hlin-frontend */\n{}\n{}",
            aurora_leptos::AURORA_CSS,
            include_str!("../../../themes/aurora-roles.css")
        )
    }

    /// `themes/aurora.css` is this Aurora's stylesheet and the roles. A new
    /// Aurora fails here until the file is written again.
    #[test]
    fn the_aurora_theme_is_this_auroras_stylesheet() {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../themes/aurora.css");
        let expected = aurora();
        if std::env::var_os("HLIN_WRITE_THEMES").is_some() {
            std::fs::write(&path, &expected).expect("themes/aurora.css is writable");
        }
        let written = std::fs::read_to_string(&path).unwrap_or_default();
        assert!(
            written == expected,
            "themes/aurora.css is not this Aurora's stylesheet and the roles; \
             run `HLIN_WRITE_THEMES=1 cargo test -p hlin-frontend`"
        );
    }

    /// The theme sets each colour role the shell sends to a module.
    #[test]
    fn the_aurora_theme_sets_every_colour_role() {
        let roles = include_str!("../../../themes/aurora-roles.css");
        for role in hlin_ui::bridge::THEME_TOKENS {
            assert!(roles.contains(&format!("{role}:")), "{role} is not set");
        }
    }
}
