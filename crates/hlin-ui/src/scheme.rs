//! The light, dark and system switch of the shell (HLIN-A-0017, point 7).
//!
//! The switch is part of the shell, not of a theme. It sets `data-theme` on
//! `<html>` to `light` or `dark`, or removes it for `system`, and keeps the
//! choice in the browser's local storage under [`STORAGE_KEY`]. The shell's
//! own colours and a theme stylesheet both read `data-theme`, so the chrome
//! follows. The shell sends each module the colours again when `<html>`
//! changes, so each module follows too.
//!
//! `index.html` of the front end puts the stored choice on `<html>` before
//! the first paint, so a light choice does not flash dark while the page
//! loads. [`INIT_SCRIPT`] is that script.

/// Where the choice is kept, in the browser's local storage.
pub const STORAGE_KEY: &str = "hlin-theme";

/// The script that `index.html` runs first: it puts a stored `light` or
/// `dark` on `<html>` before the first paint.
pub const INIT_SCRIPT: &str = r#"(function(){try{var t=localStorage.getItem("hlin-theme");if(t==="light"||t==="dark"){var d=document.documentElement;d.setAttribute("data-theme",t);d.style.colorScheme=t;}}catch(e){}})();"#;

/// What a person chose.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Scheme {
    /// Light, whatever the system says.
    Light,
    /// Dark, whatever the system says.
    Dark,
    /// What the system says (`prefers-color-scheme`).
    #[default]
    System,
}

impl Scheme {
    /// The three, in the order the switch shows them.
    pub const ALL: [Scheme; 3] = [Scheme::Light, Scheme::Dark, Scheme::System];

    /// The value of `data-theme` and of the stored choice: `light`, `dark`,
    /// or nothing for `system`.
    pub fn attribute(self) -> Option<&'static str> {
        match self {
            Scheme::Light => Some("light"),
            Scheme::Dark => Some("dark"),
            Scheme::System => None,
        }
    }

    /// The label of its button.
    pub fn label(self) -> &'static str {
        match self {
            Scheme::Light => "Light",
            Scheme::Dark => "Dark",
            Scheme::System => "System",
        }
    }

    /// The choice that a stored value or a `data-theme` names. Anything else
    /// is `system`.
    pub fn from_attribute(value: Option<&str>) -> Self {
        match value {
            Some("light") => Scheme::Light,
            Some("dark") => Scheme::Dark,
            _ => Scheme::System,
        }
    }
}

/// The choice on the page now: read from `data-theme` on `<html>`.
pub fn current() -> Scheme {
    let value = web_sys::window()
        .and_then(|window| window.document())
        .and_then(|document| document.document_element())
        .and_then(|root| root.get_attribute("data-theme"));
    Scheme::from_attribute(value.as_deref())
}

/// Put `scheme` on the page, and keep it for the next visit.
pub fn apply(scheme: Scheme) {
    let Some(window) = web_sys::window() else {
        return;
    };
    if let Some(root) = window
        .document()
        .and_then(|document| document.document_element())
    {
        let style = wasm_bindgen::JsCast::dyn_ref::<web_sys::HtmlElement>(&root)
            .map(web_sys::HtmlElement::style);
        match scheme.attribute() {
            Some(value) => {
                let _ = root.set_attribute("data-theme", value);
                if let Some(style) = &style {
                    let _ = style.set_property("color-scheme", value);
                }
            }
            None => {
                let _ = root.remove_attribute("data-theme");
                if let Some(style) = &style {
                    let _ = style.remove_property("color-scheme");
                }
            }
        }
    }
    if let Ok(Some(storage)) = window.local_storage() {
        let _ = match scheme.attribute() {
            Some(value) => storage.set_item(STORAGE_KEY, value),
            None => storage.remove_item(STORAGE_KEY),
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_choice_reads_back_as_itself() {
        for scheme in Scheme::ALL {
            assert_eq!(Scheme::from_attribute(scheme.attribute()), scheme);
        }
    }

    #[test]
    fn anything_unknown_is_the_system() {
        assert_eq!(Scheme::from_attribute(Some("hyper")), Scheme::System);
        assert_eq!(Scheme::from_attribute(Some("")), Scheme::System);
        assert_eq!(Scheme::from_attribute(None), Scheme::System);
    }

    #[test]
    fn the_first_script_reads_the_same_key_and_values() {
        assert!(INIT_SCRIPT.contains(&format!("\"{STORAGE_KEY}\"")));
        for scheme in [Scheme::Light, Scheme::Dark] {
            assert!(INIT_SCRIPT.contains(&format!("\"{}\"", scheme.attribute().unwrap())));
        }
        assert!(!INIT_SCRIPT.contains("</script"));
    }
}
