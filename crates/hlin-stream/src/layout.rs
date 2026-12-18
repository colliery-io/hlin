//! What the shell and the browser say to each other about layouts.
//!
//! The store's own [`Layout`](../../hlin/store/types/struct.Layout.html) type
//! lives in the shell, which does not build for `wasm32`. These are the shapes
//! that cross the wire, and the shell converts at its edge.
//!
//! Two deliberate differences from the stored shape. Identifiers travel as
//! strings, so the browser needs no `uuid` dependency to read a layout it will
//! only ever hand back. And `id` is optional on an item: an item the viewer has
//! just added has no identity yet, and the shell assigns one when the layout is
//! written. That keeps identifier generation on the side that owns the store,
//! which is where an identifier means something.
//!
//! A layout holds items of several types (decision HLIN-A-0015): panels, and
//! the shell components a shell is built from. Each item carries its `type`,
//! an `id` and a `position` on the grid.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

/// How many columns a surface is divided into.
///
/// Twelve, which is the usual choice for the usual reason: it divides by two,
/// three, four and six, so halves, thirds and quarters are all expressible
/// without fractions.
pub const COLUMNS: u32 = 12;

/// Where an item sits on the grid.
///
/// Column and row units, not pixels. The browser multiplies by whatever a cell
/// currently measures, so the same layout is the same arrangement on any
/// screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Placement {
    /// Its leftmost column, counting from zero.
    pub x: u32,
    /// Its topmost row, counting from zero.
    pub y: u32,
    /// How many columns wide.
    pub w: u32,
    /// How many rows tall.
    pub h: u32,
}

impl Default for Placement {
    fn default() -> Self {
        Self {
            x: 0,
            y: 0,
            w: 4,
            h: 4,
        }
    }
}

impl Placement {
    /// A placement, with every field forced into the grid.
    ///
    /// Nothing downstream should have to wonder whether a placement is
    /// sensible, so every entry point runs through here: a width of zero
    /// becomes one, a width past the edge is trimmed, and an `x` that would
    /// push the panel off the right is pulled back.
    pub fn clamped(self) -> Self {
        let w = self.w.clamp(1, COLUMNS);
        let h = self.h.max(1);
        let x = self.x.min(COLUMNS - w);
        Self { x, y: self.y, w, h }
    }

    /// One past its rightmost column.
    pub fn right(&self) -> u32 {
        self.x + self.w
    }

    /// One past its bottom row.
    pub fn bottom(&self) -> u32 {
        self.y + self.h
    }

    /// Whether these two cover any cell in common.
    pub fn overlaps(&self, other: &Self) -> bool {
        self.x < other.right()
            && other.x < self.right()
            && self.y < other.bottom()
            && other.y < self.bottom()
    }
}

/// A surface someone composed, as it travels.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LayoutDocument {
    /// Its identifier. Absent only on a layout that has never been stored.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,

    /// What the viewer called it.
    pub title: String,

    /// `personal`, `published` or `public`.
    pub visibility: String,

    /// The principal who owns it.
    #[serde(default)]
    pub owner: String,

    /// Whether the principal asking may change it.
    ///
    /// Computed by the shell rather than inferred by the browser, because the
    /// answer is the shell's to give and a browser that guessed would offer an
    /// edit that fails (decision HLIN-A-0007).
    #[serde(default)]
    pub editable: bool,

    /// What is on it: panels and shell components, in order.
    #[serde(default)]
    pub items: Vec<LayoutItem>,
}

impl LayoutDocument {
    /// An empty layout with this title, not yet stored.
    pub fn empty(title: impl Into<String>) -> Self {
        Self {
            id: None,
            title: title.into(),
            visibility: "personal".to_string(),
            owner: String::new(),
            editable: true,
            items: Vec::new(),
        }
    }

    /// The surface id to subscribe to, which is the layout's own id.
    pub fn surface_id(&self) -> Option<&str> {
        self.id.as_deref()
    }

    /// The panels on it, in order.
    pub fn panels(&self) -> impl Iterator<Item = &PanelInstanceDocument> {
        self.items.iter().filter_map(LayoutItem::as_panel)
    }

    /// The first two items that cover a cell in common, by index, if any do.
    ///
    /// The no-overlap rule holds across every item type: a bar and a panel may
    /// not share a cell any more than two panels may.
    pub fn overlapping(&self) -> Option<(usize, usize)> {
        let placements: Vec<Placement> = self
            .items
            .iter()
            .map(|item| item.position().clamped())
            .collect();
        for (i, one) in placements.iter().enumerate() {
            for (j, other) in placements.iter().enumerate().skip(i + 1) {
                if one.overlaps(other) {
                    return Some((i, j));
                }
            }
        }
        None
    }
}

/// One thing on a surface, tagged by its `type`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "kebab-case")]
pub enum LayoutItem {
    /// A panel from a platform.
    Panel(PanelInstanceDocument),
    /// The shell's bar.
    Bar(BarItem),
    /// A list of pages, drawn as tabs or a rail.
    PageSelector(PageSelectorItem),
    /// Where a chosen page opens.
    Content(ContentItem),
}

impl LayoutItem {
    /// Every item type, as it is written in `type`.
    pub const TYPES: [&'static str; 4] = ["panel", "bar", "page-selector", "content"];

    /// Its type, as it is written in `type`.
    pub fn type_name(&self) -> &'static str {
        match self {
            Self::Panel(_) => "panel",
            Self::Bar(_) => "bar",
            Self::PageSelector(_) => "page-selector",
            Self::Content(_) => "content",
        }
    }

    /// Its identifier within the surface, where it has one yet.
    pub fn id(&self) -> Option<&str> {
        match self {
            Self::Panel(item) => item.id.as_deref(),
            Self::Bar(item) => item.id.as_deref(),
            Self::PageSelector(item) => item.id.as_deref(),
            Self::Content(item) => item.id.as_deref(),
        }
    }

    /// Set its identifier.
    pub fn set_id(&mut self, id: Option<String>) {
        match self {
            Self::Panel(item) => item.id = id,
            Self::Bar(item) => item.id = id,
            Self::PageSelector(item) => item.id = id,
            Self::Content(item) => item.id = id,
        }
    }

    /// Where it sits.
    pub fn position(&self) -> Placement {
        match self {
            Self::Panel(item) => item.position,
            Self::Bar(item) => item.position,
            Self::PageSelector(item) => item.position,
            Self::Content(item) => item.position,
        }
    }

    /// Where it sits, to change.
    pub fn position_mut(&mut self) -> &mut Placement {
        match self {
            Self::Panel(item) => &mut item.position,
            Self::Bar(item) => &mut item.position,
            Self::PageSelector(item) => &mut item.position,
            Self::Content(item) => &mut item.position,
        }
    }

    /// The panel, if this is one.
    pub fn as_panel(&self) -> Option<&PanelInstanceDocument> {
        match self {
            Self::Panel(panel) => Some(panel),
            _ => None,
        }
    }

    /// The panel, if this is one, to change.
    pub fn as_panel_mut(&mut self) -> Option<&mut PanelInstanceDocument> {
        match self {
            Self::Panel(panel) => Some(panel),
            _ => None,
        }
    }
}

impl From<PanelInstanceDocument> for LayoutItem {
    fn from(panel: PanelInstanceDocument) -> Self {
        Self::Panel(panel)
    }
}

/// The shell's bar. It has no settings.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BarItem {
    /// Its identifier within the surface.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    /// Where it sits.
    #[serde(default)]
    pub position: Placement,
}

/// A list of pages in groups, which opens the chosen page in a content item.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PageSelectorItem {
    /// Its identifier within the surface.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    /// Where it sits.
    #[serde(default)]
    pub position: Placement,
    /// How it is drawn.
    #[serde(default)]
    pub style: SelectorStyle,
    /// The id of the content item it opens pages in.
    pub target: String,
    /// Its pages, in groups.
    #[serde(default)]
    pub groups: Vec<PageGroup>,
}

/// How a page selector is drawn.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SelectorStyle {
    /// Tabs in a bar.
    #[default]
    Tabs,
    /// A side rail.
    Rail,
}

/// One group of pages in a selector.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PageGroup {
    /// What the group is called.
    pub label: String,
    /// Its pages, in order.
    #[serde(default)]
    pub pages: Vec<PageEntry>,
}

/// One page in a selector, with the label a person reads.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PageEntry {
    /// What it opens.
    #[serde(flatten)]
    pub page: Page,
    /// What to call it, where it differs from the page's own name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
}

/// A page: a surface or a platform module page (HLIN-A-0017, point 7).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Page {
    /// A surface, by its id: `{ "surface": "…" }`.
    Surface(String),
    /// A platform module page: `{ "page": { "platform": "…", "path": "…" } }`.
    Page(PlatformPage),
    /// Retired: a view registered in code, `{ "view": "…" }`. Still read, so
    /// a surface that names one loads; the shell shows a placeholder with the
    /// reason (HLIN-A-0015, totality).
    View(String),
}

/// A platform module page.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlatformPage {
    /// The platform's id.
    pub platform: String,
    /// The page's path, relative to the platform's base.
    pub path: String,
}

/// Where a chosen page opens.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ContentItem {
    /// Its identifier within the surface, which a selector names as `target`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    /// Where it sits.
    #[serde(default)]
    pub position: Placement,
    /// The page it shows before one is chosen.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub initial: Option<Page>,
}

/// One panel on one surface, as it travels.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PanelInstanceDocument {
    /// Its identifier within the surface, which the stream names in every
    /// frame. Absent on a panel the viewer has just added.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,

    /// The platform the panel comes from.
    pub platform_id: String,

    /// The panel's key in that platform's manifest.
    pub panel_key: String,

    /// The kind the viewer chose, where it differs from the manifest default.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kind_override: Option<String>,

    /// The title the viewer chose.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title_override: Option<String>,

    /// Values the viewer chose for this instance's own parameters, by
    /// parameter id.
    #[serde(default)]
    pub selections: BTreeMap<String, Vec<String>>,

    /// Where it sits.
    #[serde(default)]
    pub position: Placement,
}

impl PanelInstanceDocument {
    /// A new instance of a catalogue panel, at this placement.
    pub fn new(
        platform_id: impl Into<String>,
        panel_key: impl Into<String>,
        position: Placement,
    ) -> Self {
        Self {
            id: None,
            platform_id: platform_id.into(),
            panel_key: panel_key.into(),
            kind_override: None,
            title_override: None,
            selections: BTreeMap::new(),
            position: position.clamped(),
        }
    }

    /// The manifest reference this points at, as `platform/key`.
    pub fn reference(&self) -> String {
        format!("{}/{}", self.platform_id, self.panel_key)
    }
}

/// Enough of a layout to list it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LayoutSummary {
    /// Its identifier.
    pub id: String,
    /// What the viewer called it.
    pub title: String,
    /// `personal`, `published` or `public`.
    pub visibility: String,
    /// Who owns it.
    pub owner: String,
    /// How many panels are on it.
    pub panel_count: usize,
}

// -- The picker's source ---------------------------------------------------

/// One platform's offering, as the picker needs it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CatalogPlatform {
    /// Its id, as shell configuration names it.
    pub id: String,
    /// Its display name, where a manifest has been read.
    pub name: Option<String>,
    /// Whether it answered the last time it was asked.
    ///
    /// An unreachable platform's panels are still listed, because the layout a
    /// person is composing outlives one bad poll, and a panel that vanished
    /// from the picker while its platform restarted would be worse than one
    /// that is briefly unavailable.
    pub reachable: bool,
    /// The panels a viewer may use.
    pub panels: Vec<CatalogPanel>,
    /// The limits this platform's modules run within, where it ships any.
    ///
    /// The page enforces some of these itself (a frame's request count and
    /// message rate are refused in the page, without a request) and hands all
    /// of them to each module in `init`, so it has to be told them. Absent for
    /// a platform that declares no `assets`, which has no modules to bound.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub module_limits: Option<ModuleLimits>,
    /// The navigation entries it contributes, in its manifest's order.
    ///
    /// Every entry is listed. Only one carrying a module the shell can host is
    /// a page the shell opens (specification HLIN-S-0007, *Pages*); an entry
    /// whose module was rejected is listed without one, as the link it
    /// degrades to.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub navigation: Vec<CatalogNavigation>,
}

/// One navigation entry, as the shell's own navigation needs it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CatalogNavigation {
    /// What a person reads.
    pub label: String,
    /// The entry's path, relative to its platform's base. What a module names
    /// as `page` in `navigate`, and what the page's address carries.
    pub path: String,
    /// An icon name from the shared vocabulary.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon: Option<String>,
    /// Sort hint within the platform's entries.
    #[serde(default)]
    pub weight: i64,
    /// The module the shell hosts as this entry's page, where it can.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ui: Option<CatalogUi>,
}

/// The limits a platform's modules run within, as the page needs them
/// (specification HLIN-S-0007, *Limits*).
///
/// Only what the page itself acts on or passes to a module. The asset and
/// stream-rate limits are the shell's alone to enforce and are not here.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModuleLimits {
    /// The largest `fetch` body.
    pub request_bytes: u64,
    /// The largest whole response body.
    pub response_bytes: u64,
    /// Requests one frame may have in flight, streams included.
    pub fetches_in_flight: u32,
    /// Messages one frame may send per second, stream credit excluded.
    pub messages_per_second: u32,
    /// Streamed responses one frame may hold open.
    pub streams: u32,
    /// The largest blob a module may hand back before it is unmounted.
    pub state_bytes: u64,
}

impl Default for ModuleLimits {
    /// The specification's defaults, which is what a page that was never told
    /// otherwise holds a module to.
    fn default() -> Self {
        Self {
            request_bytes: 1024 * 1024,
            response_bytes: 4 * 1024 * 1024,
            fetches_in_flight: 8,
            messages_per_second: 50,
            streams: 2,
            state_bytes: 64 * 1024,
        }
    }
}

/// The module that draws a panel, as the page needs to mount it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CatalogUi {
    /// Its entry document, relative to the platform base: `/ui/items/index.html`.
    /// The page loads it from the shell, at `/m/{platform}{entry}`.
    pub entry: String,
    /// The bridge major it speaks.
    pub bridge: u32,
}

/// One panel a platform offers.
///
/// Shared by the picker and by `/api/platforms`, so an operator's view of a
/// panel and a composer's view of it cannot drift apart.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CatalogPanel {
    /// Its key within the platform.
    pub key: String,
    /// The reference a layout stores, as `platform/key`.
    pub reference: String,
    /// Its default title.
    pub title: String,
    /// What it is for.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    /// The platform's default rendering. Absent for a panel drawn only by its
    /// platform's module, which the shell has nothing to draw with.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kind: Option<String>,
    /// The module that draws this panel, where its platform ships one.
    ///
    /// A panel with both this and `kind` is drawn by its module and falls back
    /// to the shell's drawing when the module is unavailable; a panel with
    /// only this is its module or nothing.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ui: Option<CatalogUi>,
    /// How often this panel's platform says its data is worth refetching.
    ///
    /// Absent for the many panels content with the shell's own interval.
    /// Carried because a caller cannot otherwise tell how live a panel is: the
    /// shell's configured cadence is a default and a floor, not what any
    /// particular panel gets (decision HLIN-A-0009).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub refresh_ms: Option<u64>,

    /// A design-system component the platform asked for by name.
    ///
    /// Never interpreted by the shell or the frontend: it is forwarded to
    /// whichever design pack is mounted, which draws it or declines. Absent for
    /// the overwhelming majority of panels, which want the vocabulary.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub component: Option<String>,

    /// That this panel's platform reports when its data changes.
    ///
    /// Carried for the same reason `refresh_ms` is: how live a panel is cannot
    /// be read off the shell's own settings, and this is now half the answer
    /// (specification HLIN-S-0006). A pushed panel is polled at a relaxed
    /// interval and refetched on notice, so its cadence hint stops describing
    /// how often it actually arrives.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub pushed: bool,

    /// What its data endpoint returns. Absent exactly when `kind` is.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub envelope: Option<String>,
    /// The controls it responds to, by vocabulary name.
    #[serde(default)]
    pub params: Vec<String>,
    /// The controls a viewer sets on this panel alone, with enough of each
    /// declaration to draw it.
    ///
    /// Shell-level controls, such as the time range, are not here: they are
    /// driven by one picker for the whole surface and are not a per-panel
    /// choice.
    #[serde(default)]
    pub controls: Vec<PanelControl>,
    /// Every kind that can draw this envelope, so a viewer can switch.
    #[serde(default)]
    pub available_kinds: Vec<String>,
    /// Whether it is on its way out.
    #[serde(default)]
    pub deprecated: bool,
    /// What replaces it, where the platform said.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub successor: Option<String>,
}

/// One control a viewer sets on one panel.
///
/// Taken from the panel's parameter declaration in the manifest, which is where
/// the platform said what it responds to and what to call it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PanelControl {
    /// The vocabulary name, such as `select`.
    pub param: String,
    /// The query key the chosen value is sent under, and the key it is stored
    /// against in the instance's selections.
    pub id: String,
    /// What to call it on screen.
    pub label: String,
    /// Where the platform lists the values it will accept, where it said.
    ///
    /// Not yet used: reaching it means the shell fetching on the viewer's
    /// behalf, because the browser cannot call a platform directly.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub options: Option<String>,
}

/// What the browser knows about this shell.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ClientConfig {
    /// The stream protocol the shell speaks.
    pub protocol_version: u32,
    /// How long a lost stream is merely stale before it is unreachable.
    ///
    /// Derived from the shell's own staleness setting rather than fixed, so a
    /// person watching a shell tuned for live data does not see one clock for a
    /// slow platform and a quite different one for a missing shell, with
    /// nothing on screen explaining the difference.
    pub stream_loss_grace_seconds: i64,

    /// How often the shell refetches a panel on a watched surface.
    ///
    /// Reported so the browser — and anything testing it — can tell what
    /// cadence this shell is configured for rather than assuming one. A suite
    /// that asserts a panel redraws several times a second is asserting
    /// something only some configurations can deliver, and without this it has
    /// no way to know which it is talking to.
    #[serde(default)]
    pub refresh_ms: u64,

    /// Who the browser is, as far as this shell is concerned.
    pub principal: PrincipalSummary,

    /// Whether this shell refuses every write.
    ///
    /// True where nobody signs in (HLIN-A-0012). Reported so the front end can
    /// stop offering what cannot succeed: a browser that learned this by trying
    /// would show an Edit button, let somebody arrange a whole surface, and
    /// refuse at Save — the worst moment to say it.
    ///
    /// Defaulted, so a browser built against a newer shell than it is served by
    /// assumes it may write and is told otherwise by a 403, which is the safe
    /// way round: the alternative hides composition from every older shell.
    #[serde(default)]
    pub read_only: bool,

    /// Whether the viewer is an admin of this shell's own data (HLIN-A-0016):
    /// may set the org default, make a surface public, and delete what
    /// another person published. Defaulted to false, so a browser served by an
    /// older shell offers no admin controls.
    #[serde(default)]
    pub admin: bool,

    /// Where to `POST` to end this browser's session, where the shell keeps
    /// one. Absent under strategies with nothing to end, and then the front
    /// end offers no way to try.
    #[serde(default)]
    pub sign_out: Option<String>,

    /// Whose name the page wears, and whether it has a logo.
    ///
    /// Defaulted to Hlin's own, so a browser served by an older shell, which
    /// sends none, looks as it always did.
    #[serde(default)]
    pub brand: BrandSummary,
}

/// The operator's brand, as far as the browser needs it. The colours come in a
/// stylesheet at `/brand/style.css`, and the logo at `/brand/logo`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BrandSummary {
    /// The product's name, for the bar, the title and the messages.
    pub name: String,
    /// Whether `/brand/logo` has an image to draw.
    #[serde(default)]
    pub logo: bool,
}

impl Default for BrandSummary {
    fn default() -> Self {
        Self {
            name: "Hlin".to_string(),
            logo: false,
        }
    }
}

/// The viewer, named.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PrincipalSummary {
    /// The identifier platforms are told.
    pub sub: String,

    /// What to call them on screen, where anybody knows.
    ///
    /// Optional, because plenty of principals have no display name and the
    /// shell has always sent `null` for them: `trusted-header` with no
    /// `name_header`, an `oidc` provider that returns no `name` claim, and
    /// every visitor of an open shell. This was a bare `String`, so the whole
    /// of `/api/config` failed to deserialise for exactly those principals —
    /// silently, because the browser's only response to a failed fetch is to
    /// keep its built-in defaults. A person under one of those strategies got
    /// the fallback staleness grace and a shell whose settings never reached
    /// them, with nothing on screen to say so.
    #[serde(default)]
    pub name: Option<String>,

    /// Their email, where the identity provider said.
    #[serde(default)]
    pub email: Option<String>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_shell_that_sends_no_brand_is_hlin() {
        let older = r#"{ "protocol_version": 1, "stream_loss_grace_seconds": 10,
                         "principal": { "sub": "u_dev" } }"#;
        let config: ClientConfig = serde_json::from_str(older).expect("an older shell's config");
        assert_eq!(config.brand, BrandSummary::default());
        assert_eq!(config.brand.name, "Hlin");
        assert!(!config.brand.logo);

        let branded = r#"{ "protocol_version": 1, "stream_loss_grace_seconds": 10,
                           "principal": { "sub": "u_dev" },
                           "brand": { "name": "Acme Work", "logo": true } }"#;
        let config: ClientConfig = serde_json::from_str(branded).expect("a branded config");
        assert_eq!(config.brand.name, "Acme Work");
        assert!(config.brand.logo);
    }

    #[test]
    fn a_placement_is_pulled_back_inside_the_grid() {
        let hanging = Placement {
            x: 10,
            y: 0,
            w: 8,
            h: 2,
        }
        .clamped();
        assert_eq!(hanging.w, 8, "a width that fits is kept");
        assert_eq!(
            hanging.x, 4,
            "and the panel is pulled left until it fits, rather than narrowed"
        );

        let too_wide = Placement {
            x: 3,
            y: 0,
            w: 20,
            h: 2,
        }
        .clamped();
        assert_eq!(
            (too_wide.x, too_wide.w),
            (0, COLUMNS),
            "a width past the whole grid is the whole grid, and there is one place it can sit"
        );

        let zero = Placement {
            x: 3,
            y: 1,
            w: 0,
            h: 0,
        }
        .clamped();
        assert_eq!((zero.w, zero.h), (1, 1), "nothing is allowed to be nothing");
    }

    #[test]
    fn touching_is_not_overlapping() {
        let left = Placement {
            x: 0,
            y: 0,
            w: 4,
            h: 4,
        };
        let right = Placement {
            x: 4,
            y: 0,
            w: 4,
            h: 4,
        };
        assert!(!left.overlaps(&right), "sharing an edge is sharing no cell");

        let below = Placement {
            x: 0,
            y: 4,
            w: 4,
            h: 4,
        };
        assert!(!left.overlaps(&below));

        let straddling = Placement {
            x: 3,
            y: 3,
            w: 4,
            h: 4,
        };
        assert!(left.overlaps(&straddling));
    }

    #[test]
    fn a_new_panel_carries_no_identity() {
        let panel = PanelInstanceDocument::new("orders", "queue-depth", Placement::default());
        assert!(
            panel.id.is_none(),
            "identity is the store's to assign, not the browser's"
        );
        assert_eq!(panel.reference(), "orders/queue-depth");
    }

    fn round_trip(json: serde_json::Value) -> LayoutItem {
        let item: LayoutItem = serde_json::from_value(json.clone()).expect("an item");
        assert_eq!(
            serde_json::to_value(&item).expect("it writes"),
            json,
            "it writes back as it was read"
        );
        item
    }

    #[test]
    fn a_panel_item_round_trips() {
        let item = round_trip(serde_json::json!({
            "type": "panel",
            "id": "p1",
            "platform_id": "orders",
            "panel_key": "queue-depth",
            "kind_override": "gauge",
            "selections": { "region": ["eu"] },
            "position": { "x": 0, "y": 0, "w": 4, "h": 3 }
        }));
        let panel = item.as_panel().expect("a panel");
        assert_eq!(panel.reference(), "orders/queue-depth");
        assert_eq!(item.type_name(), "panel");
    }

    #[test]
    fn a_bar_item_round_trips() {
        let item = round_trip(serde_json::json!({
            "type": "bar",
            "id": "top",
            "position": { "x": 0, "y": 0, "w": 12, "h": 1 }
        }));
        assert_eq!(item.id(), Some("top"));
        assert_eq!(item.type_name(), "bar");
    }

    #[test]
    fn a_page_selector_item_round_trips() {
        let item = round_trip(serde_json::json!({
            "type": "page-selector",
            "id": "nav",
            "position": { "x": 0, "y": 1, "w": 2, "h": 8 },
            "style": "rail",
            "target": "main",
            "groups": [
                { "label": "Mine", "pages": [
                    { "surface": "0f5e0c4a-0000-0000-0000-000000000001", "label": "Home" },
                    { "page": { "platform": "orders", "path": "/queues" } },
                    { "view": "settings", "label": "Settings" }
                ] }
            ]
        }));
        let LayoutItem::PageSelector(selector) = item else {
            panic!("a page selector");
        };
        assert_eq!(selector.style, SelectorStyle::Rail);
        let pages = &selector.groups[0].pages;
        assert_eq!(pages[0].label.as_deref(), Some("Home"));
        assert!(matches!(pages[0].page, Page::Surface(_)));
        assert_eq!(
            pages[1].page,
            Page::Page(PlatformPage {
                platform: "orders".to_string(),
                path: "/queues".to_string()
            })
        );
        assert_eq!(pages[2].page, Page::View("settings".to_string()));
    }

    #[test]
    fn a_selector_with_no_style_is_tabs() {
        let item: LayoutItem = serde_json::from_value(serde_json::json!({
            "type": "page-selector", "target": "main"
        }))
        .expect("a selector");
        let LayoutItem::PageSelector(selector) = item else {
            panic!("a page selector");
        };
        assert_eq!(selector.style, SelectorStyle::Tabs);
        assert!(selector.groups.is_empty());
    }

    #[test]
    fn a_content_item_round_trips() {
        let item = round_trip(serde_json::json!({
            "type": "content",
            "id": "main",
            "position": { "x": 2, "y": 1, "w": 10, "h": 8 },
            "initial": { "view": "welcome" }
        }));
        let LayoutItem::Content(content) = item else {
            panic!("a content item");
        };
        assert_eq!(content.initial, Some(Page::View("welcome".to_string())));

        round_trip(serde_json::json!({
            "type": "content",
            "id": "empty",
            "position": { "x": 0, "y": 0, "w": 4, "h": 4 }
        }));
    }

    #[test]
    fn an_unknown_item_type_is_not_read() {
        let error = serde_json::from_value::<LayoutItem>(serde_json::json!({
            "type": "clock", "id": "c"
        }))
        .expect_err("no such type");
        assert!(error.to_string().contains("clock"), "{error}");
    }

    #[test]
    fn items_of_any_type_may_not_overlap() {
        let mut layout = LayoutDocument::empty("Mine");
        layout.items.push(LayoutItem::Bar(BarItem {
            id: Some("top".to_string()),
            position: Placement {
                x: 0,
                y: 0,
                w: 12,
                h: 1,
            },
        }));
        layout.items.push(
            PanelInstanceDocument::new(
                "orders",
                "queue-depth",
                Placement {
                    x: 0,
                    y: 1,
                    w: 4,
                    h: 4,
                },
            )
            .into(),
        );
        assert_eq!(layout.overlapping(), None);
        assert_eq!(layout.panels().count(), 1);

        layout.items.push(LayoutItem::Content(ContentItem {
            id: Some("main".to_string()),
            position: Placement {
                x: 3,
                y: 0,
                w: 4,
                h: 2,
            },
            initial: None,
        }));
        assert_eq!(layout.overlapping(), Some((0, 2)));
    }
}
