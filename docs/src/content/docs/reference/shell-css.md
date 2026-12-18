---
title: Shell class names
description: The class names and attributes an operator's stylesheet may style.
---

Hlin draws the shell's own chrome: the bar, the page selectors, the content
components, the frames around panels, and the placeholders where a panel or a
page has no module to show. The shell draws no platform data: what is in a
panel is the platform's module, in its own frame (decision HLIN-A-0017). To
change how the chrome looks, set the colours, or write a stylesheet that
selects these names (decision HLIN-A-0015).

These names and attributes are a contract. They do not change within a major
version. Other names in the page can change at any time.

## The colours

Every colour of the chrome is one of these custom properties. The shell gives
each one a default, for light and for dark. The theme stylesheet
(`brand.theme`) can set them on `:root`, and your stylesheet can set them
again. The shell sends each module
the colour that each property resolves to, so a module can match the frame.

| Property | Is |
|---|---|
| `--hlin-surface` | The page behind everything |
| `--hlin-raised` | Bars, panels, inputs |
| `--hlin-border` | Each line between two things |
| `--hlin-text` | Reading text |
| `--hlin-dim` | Labels and captions |
| `--hlin-faint` | Controls at rest, such as a drag handle |
| `--hlin-accent` | The colour that means "this, here" |
| `--hlin-on-accent` | Text on the accent |
| `--hlin-good` | Connected |
| `--hlin-warn` | Waiting |
| `--hlin-bad` | Wrong |

The defaults are dark when the system prefers dark and `<html>` does not have
`data-theme="light"`, or when `<html>` has `data-theme="dark"`. They have no
weight (`:where()`), so a rule on `:root` in a theme or in your stylesheet
always wins.

## Light, dark and system

The bar has a switch with three buttons: Light, Dark and System. It is part
of the shell. Light sets `data-theme="light"` on `<html>`, Dark sets
`data-theme="dark"`, and System removes `data-theme`, so the page follows
`prefers-color-scheme`. The browser keeps the choice for the next visit.

The shell's defaults follow `data-theme`. Write a theme so that its colours
also follow `data-theme`, and each module follows the switch: the shell sends
each module the colours again when `<html>` changes.

## Put a theme and your stylesheet on the page

Name them in `[brand]` in `hlin.toml`. The shell puts the theme on the page
after its own stylesheet, and your stylesheet after the theme, so your rules
win. You do not rebuild the front end.

```toml
[brand]
# The theme the image ships: Aurora's stylesheet, with the colours set.
theme = "/usr/share/hlin/themes/aurora.css"
stylesheet = "/etc/hlin-brand/brand.css"
```

```css
.page-selector[data-style="rail"] .selector-page[aria-current="page"] {
  background: #003d5b;
  color: white;
}
```

## The bar

| Name | Is |
|---|---|
| `header.bar` | The bar |
| `.brand`, `.brand-logo`, `.brand-name` | The name and logo |
| `.tagline` | The title of the surface it speaks for |
| `.picker` | The time picker. `button.active` is the range in force |
| `.custom` | The boxes for a range of your own |
| `.applied`, `.applied.pending` | Whether the shell has taken the last change |
| `.saving` | A write is in flight |
| `.link`, `.link.down` | The stream: live, or reconnecting |
| `button.mode`, `button.mode.active` | Edit, and Done while composing |
| `.viewer` | Who is signed in |
| `.sign-out` | Sign out |
| `.scheme-switch` | The light, dark and system switch. Each `button` has `data-scheme` (`light`, `dark`, `system`); `aria-pressed="true"` on the choice |

## A surface

| Name | Is |
|---|---|
| `.stage`, `.stage.composing` | A surface, and the same while composing |
| `.catalog` | The panels to add, while composing |
| `.grid` | The grid of items |
| `.empty` | Said when a surface holds nothing |
| `section.panel` | A panel. `data-state`: `loading`, `ready`, `stale`, `unavailable`. `data-module`: the state of its module. `data-module-cause`: why it is `unavailable` |
| `.module-frame` | The frame of a module |
| `.module-notice` | A module's notice. `data-level`: `info`, `warning`, `error` |
| `section.item` | A shell component. `data-type`: `bar`, `page-selector`, `content`. `data-item`: its id |
| `.trouble` | What went wrong, under the bar |

## A page selector

| Name | Is |
|---|---|
| `nav.page-selector` | A page selector. `data-style`: `tabs` or `rail`. `data-target`: its content component |
| `.selector-group` | One group |
| `.selector-group-label` | A group's name |
| `a.selector-page` | One page. `aria-current="page"` on the page shown. `data-address`: its address |

While its surface is composed, a page selector is `.selector-editor`, with
`.group-edit`, `.group-label`, `.page-edit`, `.page-label`, `.add-page`,
`.add-group` and `.new-group`.

## A content component and a page

| Name | Is |
|---|---|
| `.content-missing` | A placeholder. `data-cause` says why (see [Surface JSON](../surface-json/)) |
| `section.page` | A platform's page. `data-page`: `platform/path` |
| `.page-head`, `.page-platform` | A page's heading, and its platform |
| `a.page-back` | The way back from a page at full width |
| `.page-unknown` | Said when the address names no page the shell can open. `data-cause`: `unknown` |

## Module unavailable

The shell draws this placeholder itself where a panel or a page has no module
to show. It never draws platform data in its place.

| Name | Is |
|---|---|
| `.module-unavailable` | The placeholder. `data-cause`: `unreachable` or `malformed` (the module failed), `unknown` (the platform no longer offers the panel), `malformed` (the panel has no module) |
| `.module-note` | The sentence that says why |
| `button.retry-module` | Try the module again. Only where the module failed |

## Surface as JSON

| Name | Is |
|---|---|
| `.surface-json` | The section in the catalogue |
| `.json-text` | The text |
| `.json-show`, `.json-apply`, `.json-download`, `.json-load` | Its controls |
| `.json-refused` | Why the text was refused |
