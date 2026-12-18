//! The manifest this platform serves about itself.
//!
//! Built as a value rather than a string so the binary can validate it with
//! `hlin-manifest` before serving it. A reference that is wrong is worse than
//! no reference at all, so the platform refuses to start if its own manifest
//! would be rejected.

use hlin_manifest::manifest::{
    Lifecycle, Manifest, ModuleUi, NavigationEntry, Panel, ParamDecl, Platform, Routes,
    SUPPORTED_SCHEMA_VERSION,
};
use serde_json::{Map, Value};

/// The contract version this platform declares when it is behaving.
///
/// 3.0.0 because the 13 panels that the shell drew from data are gone, and
/// `module-probe` and `module-silent` lose their data form: the shell draws no
/// platform data (HLIN-A-0017). Removing a panel key is breaking, so it is a
/// major. Every panel left is drawn by a module.
///
/// 2.4.0 adds `annotations`, drawn by a module built with the SDK, which reads
/// and writes as the viewer, and so a write route; and `module-hostile`, the
/// containment tests' subject. All additive.
///
/// 2.3.0 adds `module-context`, the probe on a panel that declares the time
/// picker and a cluster, so a module has parameters to be told and to set.
/// Adding a panel is additive.
///
/// 2.2.0 ships modules: an `assets` prefix, the routes they may read, and
/// three panels drawn by them. All additive.
///
/// 2.0.0 because a panel stopped declaring `time_range`, and `params` is
/// contract. The shell caught this before anybody noticed:
/// `angreal demo walkthrough` failed with the violation naming the exact
/// parameter, which is what HLIN-A-0002 exists to do.
pub const NORMAL_VERSION: &str = "3.0.0";

/// The panel key dropped by `--breaking`, without a major bump.
pub const BREAKING_PANEL_KEY: &str = "module-only";

/// Build the manifest for a platform of this name.
///
/// `breaking` drops one panel while leaving `contract_version` alone, which is
/// exactly the mistake the shell's runtime enforcement exists to catch
/// (decision HLIN-A-0002). It is a flag rather than a separate binary so the
/// walkthrough can restart one platform into the misbehaving state.
pub fn build(name: &str, breaking: bool) -> Manifest {
    let panels = if breaking {
        all_panels(name)
            .into_iter()
            .filter(|panel| panel.key != BREAKING_PANEL_KEY)
            .collect()
    } else {
        all_panels(name)
    };

    Manifest {
        schema_version: SUPPORTED_SCHEMA_VERSION,
        contract_version: NORMAL_VERSION.parse().expect("a valid semver constant"),
        platform: Platform {
            id: name.to_string(),
            name: title_case(name),
            icon: Some("database".to_string()),
            extra: Default::default(),
        },
        navigation: vec![
            // Two pages the shell opens at full width (HLIN-S-0007, *Pages*),
            // each drawn by a module:
            // one whose module answers, and one whose module never says
            // `ready`, which has no fallback and says it is unavailable.
            NavigationEntry {
                label: "Module page".to_string(),
                path: "module-page".to_string(),
                icon: None,
                weight: 20,
                ui: Some(module(crate::modules::PAGE)),
                extra: Default::default(),
            },
            NavigationEntry {
                label: "Page that never answers".to_string(),
                path: "silent-page".to_string(),
                icon: None,
                weight: 30,
                ui: Some(module(crate::modules::SILENT)),
                extra: Default::default(),
            },
        ],
        panels,
        health: "api/health".to_string(),
        events: Some("api/events".to_string()),
        assets: Some(crate::modules::ASSETS.to_string()),
        routes: Some(Routes {
            read: vec![crate::modules::READS.to_string()],
            write: vec![crate::annotations::WRITES.to_string()],
            extra: Default::default(),
        }),
        extra: Default::default(),
    }
}

/// Every panel this platform offers. Each is drawn by one of its modules.
fn all_panels(name: &str) -> Vec<Panel> {
    vec![
        // Three panels drawn by this platform's own modules (specification
        // HLIN-S-0007), each a hand-written page of plain JavaScript, so what
        // the shell's frame host is tested against is the wire itself and not
        // an SDK that might agree with it by accident. See `crate::modules`.
        //
        // The probe can be told to stop answering heartbeats.
        panel(
            "module-probe",
            "Module probe",
            Some("This platform's own module, asking it who is looking"),
            crate::modules::PROBE,
            vec![],
        ),
        // Loads and never says `ready`, which is what a module whose code
        // never starts looks like from outside.
        panel(
            "module-silent",
            "Module that never answers",
            Some("A module that loads and never says it is ready"),
            crate::modules::SILENT,
            vec![],
        ),
        // The probe again, under a second key: the panel `--breaking` drops.
        panel(
            BREAKING_PANEL_KEY,
            "Module, and nothing else",
            Some("Drawn only by this platform's module"),
            crate::modules::PROBE,
            vec![],
        ),
        // The probe again, on a panel with parameters: the time picker and a
        // cluster, so the shell has a context to send it and a parameter it
        // may set. The cluster's choices are the one envelope left, `options.v1`.
        panel(
            "module-context",
            "Module with parameters",
            Some("This platform's module, told the time range and a cluster"),
            crate::modules::PROBE,
            vec![
                ParamDecl::bare("time_range"),
                select("cluster", "Cluster", &format!("api/hlin/{name}-clusters")),
            ],
        ),
        // Notes pinned to moments, drawn by this platform's one module built
        // with the SDK (`module/`, served by `crate::built`): it follows the
        // time picker, reads and writes as the viewer, and the platform says
        // `changed` on its event stream after a write, so the same panel in
        // anybody else's browser reads again.
        panel(
            crate::changes::ANNOTATIONS,
            "Annotations",
            Some("Notes pinned to moments, inside the chosen time range"),
            crate::built::ANNOTATIONS_ENTRY,
            vec![ParamDecl::bare("time_range")],
        ),
        // A module that tries every way out of its frame, for the containment
        // tests (`ui/hostile`). Harmless: every attempt is made only when a
        // test asks, and the frame stops them all.
        panel(
            "module-hostile",
            "Module that tries to escape",
            Some("A module that tries to leave its frame, for the containment tests"),
            crate::modules::HOSTILE,
            vec![],
        ),
    ]
}

/// One of this platform's modules, speaking bridge major 1.
fn module(entry: &str) -> ModuleUi {
    ModuleUi {
        entry: entry.to_string(),
        bridge: 1,
        extra: Default::default(),
    }
}

/// A panel drawn by the module at `entry`, under [`crate::modules::ASSETS`].
fn panel(
    key: &str,
    title: &str,
    description: Option<&str>,
    entry: &str,
    params: Vec<ParamDecl>,
) -> Panel {
    Panel {
        key: key.to_string(),
        title: title.to_string(),
        description: description.map(str::to_string),
        kind: None,
        ui: Some(module(entry)),
        envelope: None,
        data: None,
        params,
        refresh_ms: None,
        pushed: false,
        component: None,
        lifecycle: Lifecycle::default(),
        extra: Default::default(),
    }
}

fn select(id: &str, label: &str, options: &str) -> ParamDecl {
    let mut config = Map::new();
    config.insert("id".to_string(), Value::String(id.to_string()));
    config.insert("label".to_string(), Value::String(label.to_string()));
    config.insert("options".to_string(), Value::String(options.to_string()));
    ParamDecl {
        param: "select".to_string(),
        config,
    }
}

fn title_case(name: &str) -> String {
    name.split('-')
        .map(|word| {
            let mut characters = word.chars();
            match characters.next() {
                Some(first) => first.to_uppercase().collect::<String>() + characters.as_str(),
                None => String::new(),
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}
