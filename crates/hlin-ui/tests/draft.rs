//! Composition, without a browser.
//!
//! Every gesture a person makes on a surface ends in one of these methods, so
//! this is where the composition behaviour is pinned: what adding does, what
//! removing leaves behind, and which changes are worth a write to the shell.

use hlin_stream::layout::{BarItem, LayoutDocument, LayoutItem, PanelInstanceDocument, Placement};
use hlin_ui::LayoutDraft;

fn stored(panels: Vec<PanelInstanceDocument>) -> LayoutDocument {
    LayoutDocument {
        id: Some("11111111-2222-3333-4444-555555555555".to_string()),
        title: "Mine".to_string(),
        visibility: "personal".to_string(),
        owner: "ada".to_string(),
        editable: true,
        items: panels.into_iter().map(LayoutItem::from).collect(),
        time_range: None,
    }
}

fn identified(id: &str, x: u32, y: u32, w: u32, h: u32) -> PanelInstanceDocument {
    PanelInstanceDocument {
        id: Some(id.to_string()),
        ..PanelInstanceDocument::new("orebank", "throughput", Placement { x, y, w, h })
    }
}

#[test]
fn a_layout_as_it_arrives_is_not_yet_a_change() {
    let draft = LayoutDraft::of(stored(vec![identified("a", 0, 0, 4, 4)]));
    assert!(
        !draft.dirty(),
        "opening a surface must not write it straight back, or every viewer \
         touches every layout they look at"
    );
}

#[test]
fn an_arrangement_that_overlaps_itself_is_repaired_on_arrival() {
    // A layout written by hand, or by an older shell with a different grid.
    let draft = LayoutDraft::of(stored(vec![
        identified("a", 0, 0, 6, 4),
        identified("b", 0, 0, 6, 4),
    ]));

    let a = draft.placement_of("a").expect("the panel is there");
    let b = draft.placement_of("b").expect("the panel is there");
    assert!(
        !a.overlaps(&b),
        "{a:?} and {b:?} still cover the same cells"
    );
    assert!(
        !draft.dirty(),
        "and repairing it is not itself a change worth writing"
    );
}

#[test]
fn a_shell_component_and_a_panel_never_share_a_cell() {
    let mut document = stored(vec![identified("a", 0, 0, 6, 4)]);
    document.items.insert(
        0,
        LayoutItem::Bar(BarItem {
            id: Some("top".to_string()),
            position: Placement {
                x: 0,
                y: 0,
                w: 12,
                h: 1,
            },
        }),
    );
    let mut draft = LayoutDraft::of(document);

    let bar = draft.placement_of("top").expect("the bar is there");
    let panel = draft.placement_of("a").expect("the panel is there");
    assert!(!bar.overlaps(&panel), "{bar:?} and {panel:?} share cells");
    assert_eq!(draft.panels().len(), 1, "the bar is not a panel");
    assert!(draft.panel("top").is_none());

    // Added panels and moved panels also keep clear of it.
    draft.add("orebank", "throughput");
    draft.move_to("a", 0, 0);
    assert_eq!(draft.document().overlapping(), None);
}

#[test]
fn adding_a_panel_puts_it_at_the_first_free_position() {
    let mut draft = LayoutDraft::of(stored(vec![identified("a", 0, 0, 4, 4)]));

    draft.add("smelter", "queue-depth");

    let panels = draft.panels();
    assert_eq!(panels.len(), 2);
    assert_eq!(
        panels[1].position,
        Placement {
            x: 4,
            y: 0,
            w: 4,
            h: 4
        },
        "beside what is already there, not below it"
    );
    assert!(
        panels[1].id.is_none(),
        "the browser does not invent an identity the shell has not assigned"
    );
    assert!(draft.dirty());
}

#[test]
fn removing_a_panel_closes_the_gap_it_leaves() {
    let mut draft = LayoutDraft::of(stored(vec![
        identified("top", 0, 0, 12, 3),
        identified("bottom", 0, 3, 12, 3),
    ]));

    draft.remove("top");

    assert_eq!(draft.panels().len(), 1);
    assert_eq!(
        draft.placement_of("bottom").expect("it is still there").y,
        0,
        "what is left rises, rather than leaving a band of nothing at the top"
    );
}

#[test]
fn removing_something_that_is_not_there_changes_nothing() {
    let mut draft = LayoutDraft::of(stored(vec![identified("a", 0, 0, 4, 4)]));
    draft.remove("not-a-panel");

    assert_eq!(draft.panels().len(), 1);
    assert!(
        !draft.dirty(),
        "a gesture that did nothing must not provoke a write"
    );
}

#[test]
fn dragging_a_panel_onto_another_displaces_it() {
    let mut draft = LayoutDraft::of(stored(vec![
        identified("first", 0, 0, 6, 4),
        identified("second", 6, 0, 6, 4),
    ]));

    draft.move_to("second", 0, 0);

    assert_eq!(
        draft.placement_of("second").expect("it is there").y,
        0,
        "the dragged panel lands where it was dropped"
    );
    assert_eq!(
        draft.placement_of("first").expect("it is there").y,
        4,
        "and the one it landed on moves down"
    );
    assert!(draft.dirty());
}

#[test]
fn resizing_keeps_the_panel_on_the_grid() {
    let mut draft = LayoutDraft::of(stored(vec![identified("a", 8, 0, 4, 4)]));

    draft.resize("a", 20, 2);

    let placement = draft.placement_of("a").expect("it is there");
    assert_eq!(placement.x, 8, "its left edge does not move");
    assert_eq!(placement.w, 4, "and it grows only to the right-hand edge");
    assert_eq!(placement.h, 2);
}

#[test]
fn the_depth_of_a_surface_is_how_far_down_it_goes() {
    let draft = LayoutDraft::of(stored(vec![
        identified("a", 0, 0, 6, 3),
        identified("b", 6, 0, 6, 5),
    ]));
    assert_eq!(draft.depth(), 5);
    assert_eq!(LayoutDraft::empty().depth(), 0);
}

#[test]
fn emptying_a_title_gives_the_panel_its_platforms_name_back() {
    let mut draft = LayoutDraft::of(stored(vec![identified("a", 0, 0, 4, 4)]));

    draft.rename("a", "  Overnight throughput  ");
    assert_eq!(
        draft
            .panel("a")
            .expect("it is there")
            .title_override
            .as_deref(),
        Some("Overnight throughput"),
        "and the surrounding space is not part of what they typed"
    );

    draft.rename("a", "   ");
    assert_eq!(
        draft.panel("a").expect("it is there").title_override,
        None,
        "clearing the box means 'whatever the platform calls it', not a blank heading"
    );
}

#[test]
fn a_selection_belongs_to_one_panel_and_travels_by_instance() {
    let mut draft = LayoutDraft::of(stored(vec![
        identified("a", 0, 0, 4, 4),
        identified("b", 4, 0, 4, 4),
    ]));

    draft.set_selection("a", "cluster", vec!["north".to_string()]);

    let selections = draft.selections();
    assert_eq!(selections.len(), 1, "one panel chose, not both");
    assert_eq!(
        selections["a"]["cluster"],
        vec!["north".to_string()],
        "and it is keyed by the instance the stream names"
    );

    draft.set_selection("a", "cluster", vec![]);
    assert!(
        draft.selections().is_empty(),
        "choosing nothing removes the choice rather than sending an empty one"
    );
}

#[test]
fn a_panel_with_no_identity_yet_sends_no_selections() {
    let mut draft = LayoutDraft::of(stored(vec![]));
    draft.add("orebank", "throughput");

    assert!(
        draft.selections().is_empty(),
        "there is nothing for the shell to attach them to until it has written \
         the layout"
    );
}

#[test]
fn what_the_shell_wrote_replaces_what_the_browser_had() {
    let mut draft = LayoutDraft::of(stored(vec![]));
    draft.add("orebank", "throughput");
    assert!(draft.dirty());

    // The shell answers with the same panel, now carrying an identity.
    draft.written(stored(vec![identified("assigned", 0, 0, 4, 4)]));

    assert!(!draft.dirty(), "there is nothing left to write");
    assert_eq!(
        draft.panels()[0].id.as_deref(),
        Some("assigned"),
        "and the browser now names the panel the way the stream will"
    );
}

#[test]
fn a_layout_someone_else_owns_says_so() {
    let mut document = stored(vec![]);
    document.editable = false;
    let draft = LayoutDraft::of(document);

    assert!(
        !draft.editable(),
        "the surface asks this before offering an edit that would be refused"
    );
}

#[test]
fn retitling_the_layout_to_the_same_thing_is_not_a_change() {
    let mut draft = LayoutDraft::of(stored(vec![]));

    draft.retitle("Mine");
    assert!(!draft.dirty(), "typing the same title is not an edit");

    draft.retitle("  ");
    assert!(!draft.dirty(), "and a layout is not allowed to be nameless");

    draft.retitle("Overnight");
    assert!(draft.dirty());
    assert_eq!(draft.title(), "Overnight");
}

// -- Whether the surface wants the time controls (HLIN-T-0078) --------------

/// A catalogue of two platforms: `orebank`, whose `throughput` answers to the
/// time range and whose `ledger` does not, and `checklist`, whose `items` panel
/// is a module that declares it anyway.
fn catalog() -> Vec<hlin_stream::layout::CatalogPlatform> {
    serde_json::from_value(serde_json::json!([
        {
            "id": "orebank",
            "name": "Orebank",
            "reachable": true,
            "panels": [
                {
                    "key": "throughput",
                    "reference": "orebank/throughput",
                    "title": "Throughput",
                    "kind": "timeseries",
                    "envelope": "timeseries",
                    "params": ["time_range"]
                },
                {
                    "key": "ledger",
                    "reference": "orebank/ledger",
                    "title": "Ledger",
                    "kind": "table",
                    "envelope": "table",
                    "params": ["select"]
                }
            ]
        },
        {
            "id": "checklist",
            "name": "Checklist",
            "reachable": true,
            "panels": [
                {
                    "key": "items",
                    "reference": "checklist/items",
                    "title": "Items",
                    "ui": { "entry": "/ui/items/index.html", "bridge": 1 },
                    "params": ["time_range"]
                },
                {
                    "key": "feed",
                    "reference": "checklist/feed",
                    "title": "Feed",
                    "ui": { "entry": "/ui/feed/index.html", "bridge": 1 }
                }
            ]
        }
    ]))
    .expect("the catalogue parses")
}

fn instance(id: &str, platform: &str, key: &str) -> PanelInstanceDocument {
    PanelInstanceDocument {
        id: Some(id.to_string()),
        ..PanelInstanceDocument::new(platform, key, Placement::default())
    }
}

#[test]
fn a_surface_with_nothing_that_uses_time_does_not_want_the_controls() {
    let draft = LayoutDraft::of(stored(vec![
        instance("a", "orebank", "ledger"),
        instance("b", "checklist", "feed"),
    ]));
    assert!(!draft.wants_time(&catalog()));
    assert!(
        !LayoutDraft::of(stored(vec![])).wants_time(&catalog()),
        "an empty surface has nothing to drive"
    );
}

#[test]
fn one_panel_declaring_time_range_is_enough() {
    let draft = LayoutDraft::of(stored(vec![
        instance("a", "orebank", "ledger"),
        instance("b", "orebank", "throughput"),
    ]));
    assert!(draft.wants_time(&catalog()));
}

#[test]
fn a_module_panel_declaring_time_range_counts_as_much_as_a_drawn_one() {
    let draft = LayoutDraft::of(stored(vec![instance("a", "checklist", "items")]));
    assert!(
        draft.wants_time(&catalog()),
        "whoever draws the panel, it asked for the range"
    );
}

#[test]
fn adding_a_time_driven_panel_wants_the_controls_and_removing_the_last_does_not() {
    let mut draft = LayoutDraft::of(stored(vec![instance("a", "checklist", "feed")]));
    assert!(!draft.wants_time(&catalog()));

    draft.add("orebank", "throughput");
    assert!(draft.wants_time(&catalog()));

    // A panel added in Edit has no identity until the shell answers; give it
    // the one the shell would, so it can be removed by name.
    let mut document = draft.document().clone();
    let added = document
        .items
        .iter()
        .position(|item| {
            item.as_panel()
                .is_some_and(|panel| panel.panel_key == "throughput")
        })
        .expect("the panel was added");
    document.items[added].set_id(Some("t".to_string()));
    let mut draft = LayoutDraft::of(document);
    assert!(draft.wants_time(&catalog()));

    draft.remove("t");
    assert!(
        !draft.wants_time(&catalog()),
        "the last time-driven panel is gone, and the controls with it"
    );
}

#[test]
fn a_panel_the_catalogue_does_not_know_wants_nothing() {
    let draft = LayoutDraft::of(stored(vec![
        instance("a", "gone", "throughput"),
        instance("b", "orebank", "retired"),
    ]));
    assert!(!draft.wants_time(&catalog()));
    assert!(
        !LayoutDraft::of(stored(vec![instance("a", "orebank", "throughput")])).wants_time(&[]),
        "before the catalogue has answered, nothing can be shown to want time"
    );
}

// -- A page selector's pages (HLIN-T-0116) ---------------------------------

mod selector_pages {
    use hlin_stream::layout::{
        LayoutDocument, LayoutItem, Page, PageEntry, PageGroup, PageSelectorItem, Placement,
        SelectorStyle,
    };
    use hlin_ui::LayoutDraft;

    fn surface(id: &str) -> Page {
        Page::Surface(id.to_string())
    }

    fn with_selector(groups: Vec<PageGroup>) -> LayoutDraft {
        LayoutDraft::of(LayoutDocument {
            id: Some("11111111-2222-3333-4444-555555555555".to_string()),
            title: "Mine".to_string(),
            visibility: "personal".to_string(),
            owner: "ada".to_string(),
            editable: true,
            items: vec![LayoutItem::PageSelector(PageSelectorItem {
                id: Some("nav".to_string()),
                position: Placement {
                    x: 0,
                    y: 0,
                    w: 3,
                    h: 6,
                },
                style: SelectorStyle::Rail,
                target: "main".to_string(),
                groups,
            })],
            time_range: None,
        })
    }

    fn group(label: &str, pages: &[&str]) -> PageGroup {
        PageGroup {
            label: label.to_string(),
            pages: pages
                .iter()
                .map(|id| PageEntry {
                    page: surface(id),
                    label: None,
                })
                .collect(),
        }
    }

    /// The groups as (label, [surface ids]).
    fn shape(draft: &LayoutDraft) -> Vec<(String, Vec<String>)> {
        let LayoutItem::PageSelector(selector) = &draft.document().items[0] else {
            panic!("a selector");
        };
        selector
            .groups
            .iter()
            .map(|group| {
                (
                    group.label.clone(),
                    group
                        .pages
                        .iter()
                        .map(|entry| match &entry.page {
                            Page::Surface(id) => id.clone(),
                            other => format!("{other:?}"),
                        })
                        .collect(),
                )
            })
            .collect()
    }

    fn labels(draft: &LayoutDraft, group: usize) -> Vec<Option<String>> {
        let LayoutItem::PageSelector(selector) = &draft.document().items[0] else {
            panic!("a selector");
        };
        selector.groups[group]
            .pages
            .iter()
            .map(|entry| entry.label.clone())
            .collect()
    }

    fn s(text: &str) -> String {
        text.to_string()
    }

    #[test]
    fn groups_are_added_renamed_moved_and_removed() {
        let mut draft = with_selector(vec![group("A", &["a"])]);
        draft.add_group("nav", "  B ");
        assert!(draft.dirty());
        assert_eq!(
            shape(&draft),
            vec![(s("A"), vec![s("a")]), (s("B"), vec![])]
        );

        draft.rename_group("nav", 1, "Bee");
        draft.move_group("nav", 1, 0);
        assert_eq!(
            shape(&draft),
            vec![(s("Bee"), vec![]), (s("A"), vec![s("a")])]
        );

        draft.remove_group("nav", 1);
        assert_eq!(shape(&draft), vec![(s("Bee"), vec![])]);
    }

    #[test]
    fn a_group_keeps_a_name() {
        let mut draft = with_selector(vec![group("A", &[])]);
        draft.add_group("nav", "   ");
        draft.rename_group("nav", 0, "");
        assert_eq!(shape(&draft), vec![(s("A"), vec![])]);
        assert!(!draft.dirty(), "nothing changed, so nothing to write");
    }

    #[test]
    fn pages_are_added_moved_and_removed_within_and_across_groups() {
        let mut draft = with_selector(vec![group("A", &["a", "b"]), group("B", &["c"])]);
        draft.add_page("nav", 0, surface("d"));
        assert_eq!(shape(&draft)[0].1, vec![s("a"), s("b"), s("d")]);

        draft.move_page("nav", (0, 2), (0, 0));
        assert_eq!(shape(&draft)[0].1, vec![s("d"), s("a"), s("b")]);

        // Into another group, past its end: at its end.
        draft.move_page("nav", (0, 0), (1, 9));
        assert_eq!(
            shape(&draft),
            vec![
                (s("A"), vec![s("a"), s("b")]),
                (s("B"), vec![s("c"), s("d")])
            ]
        );

        draft.remove_page("nav", 1, 0);
        assert_eq!(shape(&draft)[1].1, vec![s("d")]);
    }

    #[test]
    fn a_page_is_renamed_and_an_empty_name_gives_back_its_own() {
        let mut draft = with_selector(vec![group("A", &["a"])]);
        draft.rename_page("nav", 0, 0, " Alpha ");
        assert_eq!(labels(&draft, 0), vec![Some(s("Alpha"))]);
        draft.rename_page("nav", 0, 0, "");
        assert_eq!(labels(&draft, 0), vec![None]);
    }

    #[test]
    fn a_place_that_is_not_there_changes_nothing() {
        let mut draft = with_selector(vec![group("A", &["a"])]);
        let before = shape(&draft);
        draft.add_page("nav", 5, surface("x"));
        draft.add_page("other", 0, surface("x"));
        draft.move_page("nav", (0, 3), (0, 0));
        draft.move_page("nav", (0, 0), (4, 0));
        draft.move_group("nav", 2, 0);
        draft.remove_group("nav", 3);
        draft.remove_page("nav", 0, 7);
        draft.rename_page("nav", 0, 7, "x");
        assert_eq!(shape(&draft), before);
        assert!(!draft.dirty());
    }

    // -- As text ------------------------------------------------------------

    #[test]
    fn what_is_exported_imports_back_to_the_same_surface() {
        let mut draft = with_selector(vec![group("A", &["a", "b"])]);
        let text = draft.export();
        assert!(text.contains("\"page-selector\""), "{text}");
        assert!(
            !text.contains("\"owner\""),
            "who owns it is not the text's: {text}"
        );

        let before = draft.document().clone();
        draft.import(&text).expect("its own export");
        assert_eq!(draft.document(), &before);
    }

    #[test]
    fn an_import_takes_title_and_items_and_keeps_who_owns_it() {
        let mut draft = with_selector(vec![]);
        draft
            .import(
                r#"{ "title": "Renamed", "items": [
                    { "type": "content", "id": "main", "position": { "x": 0, "y": 0, "w": 6, "h": 4 } },
                    { "type": "bar", "id": "bar", "position": { "x": 0, "y": 0, "w": 12, "h": 1 } }
                ] }"#,
            )
            .expect("a surface");
        assert!(draft.dirty());
        assert_eq!(draft.title(), "Renamed");
        assert_eq!(draft.document().items.len(), 2);
        assert_eq!(draft.document().owner, "ada");
        assert_eq!(draft.document().visibility, "personal");
        assert_eq!(
            draft.surface_id(),
            Some("11111111-2222-3333-4444-555555555555")
        );
        // Settled onto the grid, as anything that arrives is.
        assert_ne!(
            draft.placement_of("main"),
            draft.placement_of("bar"),
            "two items never share a cell"
        );
    }

    #[test]
    fn an_import_that_is_not_a_surface_is_refused_and_changes_nothing() {
        for (text, says) in [
            ("not json", "not JSON"),
            (r#"{ "title": "x" }"#, "needs `items`"),
            (r#"{ "panels": [] }"#, "`panels` is now `items`"),
            (r#"{ "items": [ { "type": "widget" } ] }"#, "`widget`"),
            (r#"{ "items": [ { "id": "x" } ] }"#, "type ``"),
            (
                r#"{ "items": [ { "type": "bar", "id": "x" }, { "type": "bar", "id": "x" } ] }"#,
                "Two items have the id `x`",
            ),
            (
                r#"{ "items": [ { "type": "page-selector", "id": "s" } ] }"#,
                "could not be read",
            ),
        ] {
            let mut draft = with_selector(vec![group("A", &["a"])]);
            let before = draft.document().clone();
            let reason = draft.import(text).expect_err(text);
            assert!(reason.contains(says), "{text}: {reason}");
            assert_eq!(draft.document(), &before, "{text}");
            assert!(!draft.dirty(), "{text}");
        }
    }
}

/// A layout keeps one time range (HLIN-A-0017, point 5). Setting it is a
/// change to write; setting what it already holds is not.
#[test]
fn the_time_range_is_kept_with_the_layout() {
    let mut draft = LayoutDraft::of(stored(Vec::new()));
    assert_eq!(draft.time_range(), None);

    let hour = hlin_stream::layout::SurfaceRange::Last { seconds: 3600 };
    draft.set_time_range(Some(hour));
    assert!(draft.dirty());
    assert_eq!(draft.document().time_range, Some(hour));

    draft.written(draft.document().clone());
    draft.set_time_range(Some(hour));
    assert!(!draft.dirty(), "the same range again is nothing to write");
}
