//! A widget, described in a few lines, and the manifest built from it.
//!
//! Every widget is a platform with one panel, drawn by its own module. What
//! differs between them is a name, a title, whether people share what it
//! shows, and whether it follows the surface's time range. The shell draws no
//! data of its own (HLIN-A-0017), so a panel is its module and nothing else.
//! Everything else in the manifest is the same for all twenty, and lives here
//! once:
//!
//! | Field | Always |
//! |---|---|
//! | `assets` | `/ui/` |
//! | `ui.entry` | `/ui/{panel}/index.html` |
//! | `routes` | read and write under `/api/` |
//! | `events` | `api/events` |
//! | `health` | `api/health` |
//! | `params` | `time_range` where the widget is over time, none otherwise |
//!
//! One prefix for reads and writes, because a widget authorizes every request
//! itself and needs no protecting from its own module; what is outside it (the
//! manifest) no page can reach through the shell at all.

use hlin_manifest::manifest::{
    Lifecycle, Manifest, ModuleUi, Panel, ParamDecl, Platform, Routes, SUPPORTED_SCHEMA_VERSION,
};

/// The contract version every widget declares.
///
/// 1.1.0 because a widget ships a module (`assets` and `ui`), which is what
/// 1.1.0 added for the sample platforms.
pub const CONTRACT_VERSION: &str = "1.1.0";

/// Where every widget's module assets live.
pub const ASSETS: &str = "/ui/";

/// The prefix a widget's module may read and write under.
pub const API_PREFIX: &str = "/api/";

/// Where every widget's event stream is.
pub const EVENTS: &str = "api/events";

/// Where every widget answers health.
pub const HEALTH: &str = "api/health";

/// One widget: everything about it the shell is told.
pub struct Widget {
    /// The panel's key. Layouts name the panel `{platform}/{panel}`.
    pub panel: &'static str,
    /// The platform's display name, as the panel picker shows it.
    pub name: &'static str,
    /// An icon name, from the shell's vocabulary.
    pub icon: &'static str,
    /// The panel's default title.
    pub title: &'static str,
    /// What the panel shows, for the panel picker.
    pub description: &'static str,
    /// Whether one person's change is something everybody sees.
    ///
    /// Declared as the panel's `pushed`. Every widget announces its writes
    /// regardless (the same person in two browsers wants both to agree); only
    /// a shared one promises it.
    pub shared: bool,
    /// Whether the panel follows the surface's time range. It then declares
    /// `time_range`, which makes the shell show its time picker and send the
    /// range to the module in `context`.
    pub over_time: bool,
    /// Where Trunk puts this widget's built module, in this repository:
    /// `concat!(env!("CARGO_MANIFEST_DIR"), "/module/dist")`, so it is the
    /// widget crate's directory and not this one's.
    pub built: &'static str,
}

impl Widget {
    /// Where the panel's module entry is.
    pub fn entry(&self) -> String {
        format!("{ASSETS}{}/index.html", self.panel)
    }

    /// Where the module's files are served from.
    pub fn module_dir(&self) -> String {
        format!("{ASSETS}{}/", self.panel)
    }

    /// The manifest for this widget, served as the platform called `id`.
    pub fn manifest(&self, id: &str) -> Manifest {
        Manifest {
            schema_version: SUPPORTED_SCHEMA_VERSION,
            contract_version: CONTRACT_VERSION.parse().expect("a valid semver constant"),
            platform: Platform {
                id: id.to_string(),
                name: self.name.to_string(),
                icon: Some(self.icon.to_string()),
                extra: Default::default(),
            },
            navigation: vec![],
            panels: vec![Panel {
                key: self.panel.to_string(),
                title: self.title.to_string(),
                description: Some(self.description.to_string()),
                kind: None,
                ui: Some(ModuleUi {
                    entry: self.entry(),
                    bridge: 1,
                    extra: Default::default(),
                }),
                envelope: None,
                data: None,
                params: if self.over_time {
                    vec![ParamDecl::bare(hlin_manifest::params::TIME_RANGE)]
                } else {
                    vec![]
                },
                refresh_ms: None,
                pushed: self.shared,
                component: None,
                lifecycle: Lifecycle::default(),
                extra: Default::default(),
            }],
            health: HEALTH.to_string(),
            events: Some(EVENTS.to_string()),
            assets: Some(ASSETS.to_string()),
            routes: Some(Routes {
                read: vec![API_PREFIX.to_string()],
                write: vec![API_PREFIX.to_string()],
                extra: Default::default(),
            }),
            extra: Default::default(),
        }
    }

    /// Why the shell would refuse or partly ignore this widget's manifest, if
    /// it would.
    ///
    /// A reference that is wrong is worse than none, so [`crate::serve()`]
    /// refuses to start a widget this says anything about, and every widget's
    /// tests call it.
    pub fn defects(&self, id: &str) -> Option<String> {
        let document = self.manifest(id);
        let checked = hlin_manifest::validate(&document, id);
        if let Some(defect) = &checked.document {
            return Some(format!("the manifest is malformed: {defect}"));
        }
        if !checked.rejected().is_empty() {
            return Some(format!("the shell rejects {:?}", checked.rejected()));
        }
        if !checked.unusable_routes.is_empty() {
            return Some(format!("unusable routes: {:?}", checked.unusable_routes));
        }
        if let Some(events) = &checked.unusable_events {
            return Some(format!("unusable events: {events:?}"));
        }
        if let Some(assets) = &checked.unusable_assets {
            return Some(format!("unusable assets: {assets:?}"));
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn widget(over_time: bool) -> Widget {
        Widget {
            panel: "count",
            name: "Counter",
            icon: "hash",
            title: "Counter",
            description: "A number",
            shared: true,
            over_time,
            built: "/nowhere",
        }
    }

    #[test]
    fn a_widget_is_a_module_and_nothing_else() {
        // HLIN-A-0017: the shell draws no data, so a panel has no `kind`,
        // `envelope` or `data` to fall back to.
        assert_eq!(widget(false).defects("counter"), None);
        let document = widget(false).manifest("counter");
        let panel = document.panel("count").unwrap();
        assert_eq!(panel.ui.as_ref().unwrap().entry, "/ui/count/index.html");
        assert_eq!(panel.kind, None);
        assert_eq!(panel.envelope, None);
        assert_eq!(panel.data, None);
        assert!(panel.params.is_empty());
        assert!(panel.pushed);
    }

    #[test]
    fn a_widget_over_time_declares_the_time_range_and_nothing_more() {
        assert_eq!(widget(true).defects("counter"), None);
        let document = widget(true).manifest("counter");
        let panel = document.panel("count").unwrap();
        let params: Vec<_> = panel
            .params
            .iter()
            .map(|param| param.param.as_str())
            .collect();
        assert_eq!(params, [hlin_manifest::params::TIME_RANGE]);
        assert_eq!(panel.data, None);
    }

    #[test]
    fn the_entry_is_under_the_assets_prefix_the_shell_serves() {
        let widget = widget(false);
        assert!(hlin_manifest::path::falls_under(ASSETS, &widget.entry()));
    }
}
