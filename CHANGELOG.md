# Changelog

All notable changes to this project will be documented in this file.

## [Unreleased]

### Changed

- **The README and the docs follow HLIN-A-0017** (HLIN-T-0128). The README
  describes one way to be in Hlin (a module for each panel and page), says
  how a platform joins (`hlin-platform` and `templates/panel`), gives the
  weight of a frame (HLIN-D-0009) and the success sentence of the vision. The
  sections on panels drawn by the shell, view kinds and `hlin-view` are
  removed. The docs home page, the demo brand stylesheet, the chart and code
  comments no longer name a design pack, a view kind or a shell-drawn panel.
- **One front end, with no code hooks** (HLIN-T-0127, HLIN-A-0017 point 7).
  The repository builds one front end, `crates/hlin-frontend`, and the image
  ships it at `/home/hlin/frontend`. `examples/frontend-demo`,
  `examples/frontend-aurora` and `examples/frontend-gallery` are removed, with
  the gallery's `?theme=` address. An operator sets the look in configuration
  only: `[brand] theme` is a stylesheet the shell serves at
  `/brand/theme.css`, after its own and before `[brand] stylesheet`. It is
  checked at start like the other brand files (css, at most 1 MiB) and read
  again on each request. The image ships Aurora's theme at
  `/usr/share/hlin/themes/aurora.css` (from `themes/aurora.css`: Aurora's
  stylesheet, Apache-2.0, and `themes/aurora-roles.css`). The bar has a light,
  dark and system switch, `.scheme-switch`, that sets `data-theme` on
  `<html>` and keeps the choice in the browser; each module follows it. A
  page is a surface or a platform's page: `{ "view": "<id>" }` is retired. A
  surface that still names a view loads, and its content component shows a
  placeholder with `data-cause="view-removed"` (was `no-such-view`).
  `angreal ui build` and `ui watch` lose `--which`; `angreal demo up` loses
  the `gallery` flavour, and `aurora`, `brand` and `twenty` set
  `[brand] theme`. `demo/shell.json` opens platform pages.
  - **Breaking, `hlin-ui`:** `App` takes no props: `theme`, `bar` and `views`
    are removed. `hlin_ui::Views` and `Bar`'s `extra` prop are removed.
    `content::open` takes no views, and `Opened::View` and
    `Missing::NoSuchView` are removed (`Missing::ViewRemoved` is new). New:
    `hlin_ui::scheme`, and `brand::THEME_PATH`.
  - **Breaking, Helm chart:** `config.frontendImage`,
    `config.frontendImagePullPolicy` and `config.frontendImagePath` are
    removed, with the init container that copied a front end. New:
    `config.brand.theme`, `aurora` for the theme the image ships, or a key in
    `config.brand.existingConfigMap`.
- **The manifest loses the data form; schema version 2** (HLIN-T-0126,
  HLIN-A-0017). Breaking for `hlin-manifest` on crates.io: the next release
  must raise its minor version. A panel is always a module: `Panel` has no
  `kind`, `envelope`, `data`, `refresh_ms`, `pushed` or `component`, and
  `DataDecl` and `drawn_by_shell` are gone. A panel without `ui` is refused
  (`PanelDefect::NoModule`, which names the panel); `NothingToDraw`,
  `MissingField`, `InvalidDataPath` and `NotAPanelEnvelope` are gone. A
  manifest that still sends a removed field is read, and the field is ignored.
  The envelopes keep `options.v1` only; `scalar.v1`, `series.v1`, `records.v1`
  and `status.v1` are retired. The diff has no `EnvelopeChanged`,
  `DataChanged`, `KindChanged`, `DataAdded` or `DataRemoved`. `time_range` is
  a plain parameter: a navigation entry with `ui` may declare `params`
  (`time_range` only), which is contract (`PageParamAdded`,
  `PageParamRemoved`). `SUPPORTED_SCHEMA_VERSION` is 2. What a platform must
  change: give each panel `ui` and declare `assets`, drop the removed fields,
  set `schema_version` to 2. The catalogue (`CatalogPanel`) has no `kind`,
  `envelope`, `refresh_ms`, `component`, `pushed` or `available_kinds`; a
  layout's panel has no `kind_override` and no `customizations`. An old layout
  that has them still loads. `hlin-widget-support`'s `Widget` has no `shared`.
- **The contract hash has a version, and an upgrade re-baselines**
  (HLIN-T-0126, HLIN-A-0002). `CONTRACT_HASH_VERSION` is 2: the canonical form
  no longer holds `envelope` and `data`. The store keeps the version with each
  hash (migration `0007_manifest_v2`, rows before it read as 1). On the first
  poll after an upgrade the registry takes the new hash as the baseline and
  judges nothing, so a changed canonical form raises no violation; the polls
  after are judged as before. The migration also strips `kind_override` and
  `customizations` from stored panel items.
- **The shell has no aggregator: the stream of a surface carries `changed`
  only** (HLIN-T-0125, HLIN-A-0017). The shell fetches, polls and streams no
  panel data. The stream sends `changed` from a platform's event stream and
  from a module's write, and, when a platform's event stream connects again,
  `changed` for each panel the platform offers, which mounts again a module
  given up on as unreachable. One surface serves a layout for every viewer;
  dedup per principal (HLIN-A-0004) went with the aggregator. Removed: the
  `panel` and `surface` frames (`PanelFrame`, `WireState`, `WireCause`,
  `SurfaceFrame`), `ParamsRequest`, the route
  `POST /api/stream/{surface}/params`, `refresh_ms` and
  `stream_loss_grace_seconds` from `/api/config` and `ClientConfig`, the
  page's `SurfaceState` and its "applied" indicator (`.applied` in the bar is
  now `.spacer`). The timings of data in `[timings]` — `refresh_ms`,
  `refresh_floor_ms`, `staleness_ms`, `retry_from_ms` and `retry_ceiling_ms`
  — are accepted and ignored: a shell whose file sets them starts and warns
  once for each. Selections and the time range are the page's: it sends them
  to each module as `context`, and saves them with the layout where the viewer
  may write; an anonymous viewer's stay in their page. A layout keeps its time
  range: `LayoutDocument` has `time_range` (`{"last": {"seconds": n}}` or
  `{"between": {"from", "to"}}`), and the surface opens at it.
- **The page of the shell draws no platform data, and its theme is a
  stylesheet** (HLIN-T-0124, HLIN-A-0017). Each panel and each page is a
  platform's module. A panel whose module fails is `unavailable`, with its
  cause and a retry; the shell draws no table in its place. A panel that its
  platform no longer offers, or that has no module, is `unavailable` too. The
  shell draws these placeholders itself: `.module-unavailable` (with
  `data-cause`) and `.page-unknown`. The picker offers module panels only, and
  a panel has no choice of kind. `App` has no `pack`; it takes `theme`, a
  stylesheet put after the shell's own and before the brand stylesheet. With
  no theme, each `--hlin-*` colour has a default, light and dark. The Aurora
  front ends use Aurora's stylesheet and `examples/frontend-aurora/theme.css`;
  the gallery takes `?theme=aurora` (was `?pack=aurora`). The crates
  `hlin-view` and `hlin-pack-demo` are removed, with `hlin_ui::Drawer` and
  `hlin_ui::PanelView`. The catalogue sends `available_kinds` empty. The
  browser specs `components`, `degradation` and `live`, and the tests of a
  pack's filter, brush and kind switch, are removed.
- **The widgets, the checklist and the feed declare no fallback**
  (HLIN-T-0122, HLIN-A-0017). Their panels are their modules: no `kind`,
  `envelope` or `data`, and no route that serves an envelope for the shell to
  draw. The checklist keeps `api/hlin/lists`, the `options.v1` its list
  picker reads. Where a module cannot load, the shell says the panel cannot
  be shown. A platform built on `hlin-widget-support` drops `fallback` from
  its `Widget` and `Widget<S>` becomes `Widget`; one that follows the time
  range sets `over_time: true`, which declares `time_range`.
- **The reference platform offers module panels and module pages only**
  (HLIN-T-0131, HLIN-A-0017). `hlin-sample-platform` drops its 13 data
  panels, the `api/hlin/*` data routes, the data generator, the timed change
  driver, the Overview link with no module and `--restrict-health-to`.
  `module-probe` and `module-silent` lose their data form. Its contract is
  3.0.0. `{name}-clusters` stays, for `module-context`. The event stream
  announces `annotations` after a note is pinned. `--breaking` drops
  `module-only`; `angreal demo walkthrough` asserts the violation through
  `/api/platforms` and the shell log, and `angreal demo compose` builds a
  surface of module panels.
- `PanelState`, `Cause` and `Intent` are defined in `hlin_stream::panel`
  (HLIN-T-0123). `hlin-view` re-exports them, so `hlin_view::PanelState`
  still works. `hlin-stream` no longer depends on `hlin-view`; `hlin-view`
  depends on `hlin-stream`.
- `colliery-io-aurora` 0.5.0 → 0.6.1 in the two front ends and the checklist
  and feed modules. Aurora's graph view is styled in `HLIN_CSS` now.
- The API reference is rendered by plissken 0.2.0: private items are left
  out, so `hlin-manifest::tests` has no page (its old address goes to
  `hlin-manifest`), and the reference has its own index page.
- The docs theme `starlight-aurora` 0.2.1 → 0.3.0.
- The API reference is rendered by plissken 0.2.1 (was 0.2.0): intra-doc
  links resolve by the whole path (HLIN-T-0110).
- A layout holds `items`, not `panels` (HLIN-T-0111, HLIN-A-0015). Each item
  has a `type` (`panel`, `bar`, `page-selector`, `content`), an `id` and a
  `position`. `/api/layouts` takes and returns this shape, and refuses an
  item of an unknown type, a body that still sends `panels`, and two items
  with one id. Postgres keeps the items as one JSON column on `layouts`;
  migration 0005 drops `panel_instances`, and stored panels are not kept.

- **An anonymous shell shows only public surfaces** (HLIN-T-0117,
  HLIN-A-0016). It used to show every published surface. An existing
  anonymous shell shows nothing until an admin makes a surface public: sign in
  to a shell with `trusted-header` or `oidc` on the same database, as an
  admin, and set the surface's visibility to `public`. Reading a surface that
  is not public, by link or by stream, is refused.
- `GET /api/layouts/home` for a person with no surface of their own opens the
  org default, if one is set. With no default it still creates one.

### Added

- **A template of a simple panel, `templates/panel`** (HLIN-T-0130,
  HLIN-A-0017 point 8). `angreal init <hlin>/templates/panel` makes a
  platform of one panel: a server on `hlin-platform` and a module that
  fetches one address and draws the answer with Aurora. Three examples: a
  number (`StatTile`), a chart over the time range (`Sparkline`) and a table
  (`Table`). The module is under 40 lines, and about 200 KiB with gzip in a
  release build. The quickstart of the docs starts from it.
  - The module fetches again on `changed`, on a new context, and on a timer
    that the platform sets in one place (`EVERY`), because the shell polls no
    data (HLIN-A-0017 point 3a).
  - `hlin-module`: `start`, `Module::refresh`, `Module::fetch_json` and
    `Module::follow`, and `Host::every` for the timer.
  - `hlin-platform`: `shell_verifier`, and re-exports of `hlin_identity` and
    `hlin_manifest`.
  - The module of the status widget is made from the template (the `number`
    example). It draws the uptime of the last day, from the new
    `GET /api/status/uptime`; the choice of a service stays in its own UI.
  - `angreal template check` renders each example and checks it; a CI job
    runs it. `--release` also builds each module with Trunk and gives its
    size.
- **`hlin-platform`, the server side of a platform** (HLIN-T-0129,
  HLIN-A-0017 point 8). A public crate, on axum: the base path, the manifest,
  the module files, the token check (with `hlin-identity`), idempotency, the
  event stream and refusals in words. Its README has a platform of one panel.
  The name is a proposal until the owner confirms it.
  - The code came from `hlin-widget-support`: `Platform`, `Viewer`, `Write`,
    `Reply`, `Refusal`, `ModuleFiles`, `display_name` and the idempotency
    memory. `Platform::new` takes a `Manifest`, and `with_module` serves a
    panel's module. `Change` and `Reply::announcing` name the panel and
    selections of a change. `SignedIn` replaces the private local user.
  - Each widget imports these from `hlin-platform`. `hlin-widget-support`
    keeps `Widget`, the layout of a widget's origin, `run`, `dist!` and the
    test helpers.
  - The checklist and the feed use its idempotency memory and its module
    files, and keep no copy. The checklist's replay header is now
    `Idempotency-Replayed`, as the feed's is (was `Idempotent-Replayed`).
- The admin role (HLIN-T-0117, HLIN-A-0016). An admin may set the org
  default, make a surface `public`, and delete a published or public surface
  someone else owns. Admins are named in `[admin] principals`, by
  `admin_groups` under `trusted-header` (read from `groups_header`), and by
  `admin_claim` and `admin_values` under `oidc` (read at sign-in). Nobody is
  an admin under `anonymous`; under `dev`, only a listed principal.
  `/api/config` carries `admin`. The chart has `config.admin.principals`,
  `trustedHeader.adminGroups`, `oidc.adminClaim` and `oidc.adminValues`.
- Visibility `public`: open to anonymous viewers as well. Only an admin sets
  it; `published` stays open to anyone signed in.
- `GET/PUT/DELETE /api/layouts/default`: the one org default surface. Anyone
  who may view it reads it; an admin sets it (`{ "id": … }`, a published or
  public surface) and clears it. A default whose owner makes it personal again
  is not served.
- Migration 0006: `public` in the visibility check, the `org_default` table
  (cleared when its layout is deleted), and `sessions.admin_claim`. Sessions
  from before it have no admin claim until the next sign-in.
- A surface draws its shell components in their cells (HLIN-T-0113,
  HLIN-A-0015). A `bar` item draws the surface's bar without the time picker
  or Edit. A `content` item opens its `initial` page: a surface, one level
  deeper, with its own stream; a platform's module page; or a view the front
  end registers with `App`'s new `views` prop (`hlin_ui::Views`). Surfaces
  open at most two levels below the outermost. A page that cannot be opened —
  too deep, already open around it, not offered, not registered, not
  fetched — shows a placeholder with the reason. Every surface on screen
  follows the outermost time picker.
- The page selector (HLIN-T-0114). A `page-selector` item draws its pages in
  groups, as `tabs` or a `rail`, and opens the chosen page in the content
  component it names as `target`. A page's label is its surface's title, its
  platform's label, or its view's id, unless the layout gives one. The
  address names what each content component shows, one query parameter per
  component (`?main=/s/…`; inside it, `main.inner=…`), so a reload, a link and
  back and forward open the same pages.
- The shell at `/` is a surface (HLIN-T-0115). Hlin draws its own: a bar, a
  rail of the person's surfaces and the platforms' pages, and their home
  surface in `main`. `GET /api/shell` serves it. An operator replaces it with
  `default_surface` in hlin.toml, a JSON file of shell components checked at
  startup (a file that cannot be read, holds a panel, or has an item without
  an id stops the shell); the chart takes it as `config.defaultSurface`.
  Edit composes the surface open in the shell's first content component.
  `/s/{id}` still opens a surface on its own, and `/page/…` a page at full
  width, with a way back. The row of page links under the bar is gone; the
  rail lists the same pages.
- Editing pages, and a surface as JSON (HLIN-T-0116). While a surface is
  composed, its page selectors show their groups and pages as controls: add a
  page from the person's surfaces, the platforms' pages and the front end's
  views; rename, reorder and remove pages and groups; add a group. The
  composing catalogue shows the surface as JSON, to edit and apply, download,
  or load from a file. Text that is not a surface is refused with the reason,
  and the surface stays as it was.
- Docs for shell components (HLIN-T-0118): how to build the shell at `/`,
  the surface JSON, and the class names an operator's stylesheet may style,
  which do not change within a major version. A browser test proves the
  default shell end to end, and the branded demo's stylesheet restyles the
  page selector by its class names.

### Fixed

- A module panel's `data-state` follows its module again (HLIN-T-0132). It
  stayed `loading` while `data-module` said `ready`: the attribute read a
  closure over two memos, one of which reads the other, and its render effect
  missed the change. It now reads one memo.

## [0.1.1] — 2026-10-06

Hlin is on Aurora 0.5.0, in light and dark (COLLIERY-I-0608), and an operator
can white-label it with no rebuild (COLLIERY-I-0609).

### Added

- `[brand]` in `hlin.toml`: a `name`, and a `logo`, `favicon` and
  `stylesheet` from files. The shell serves them, unauthenticated, at
  `/brand/logo`, `/favicon.ico` and `/brand/style.css` (an empty sheet when
  none is set), checks them at startup and reads them again on every request.
  `/api/config` carries `brand`.
- `hlin-ui` shows the brand's name and logo in the bar and the tab, and in the
  messages that name the product, and links the brand stylesheet after the
  pack's. The front ends' `<title>` is empty until then.
- The chart's `config.brand`, from a ConfigMap you create.
- `angreal demo up --with brand`, and `e2e/tests/brand.spec.js`.
- `App` takes an optional `bar`: the front end's own controls, at the end of
  the bar. `hlin-ui` draws it and knows nothing about it.
- `frontend-aurora`, and `frontend-gallery` under `?pack=aurora`, offer
  Aurora's Light / Dark / System switch in the bar, and restore the choice
  before the first paint.

### Changed

- `colliery-io-aurora` 0.3.1 → 0.5.0 in the two front ends and the checklist
  and feed modules.
- A module is sent each `--hlin-*` role as the colour the page resolves it to
  (`rgb(...)`), not as the text the pack declared. Aurora 0.4+ declares
  `light-dark(...)`, which neither a frame nor the shell's light-or-dark
  judgement could read.

- The bar wraps when its contents outgrow a line, and the catalogue sticks
  below it at its measured height rather than at 49px.

### Fixed

- A module follows a theme switch on the page. The theme was re-sent only when
  the operating system's preference changed; it is now also re-sent when
  `<html>` changes an attribute.

## [0.1.0] — 2026-09-26

Hlin is now the place people work across many systems, not only a vantage over
them. Platforms ship their own UI as modules; the shell runs each one in a
sandboxed frame and owns the page, the person and the wire (HLIN-A-0014). The
shell can still draw a panel from data itself, and does when a module cannot
load.

### Breaking

- `hlin-manifest`: `Panel.kind`, `envelope` and `data` are optional, because a
  panel may be drawn only by its platform's module. Code that builds a `Panel`
  by hand must say which it is; `Panel::drawn_by_shell()` returns all three
  when all are present.
- The shell's default origin, with no `public_url`, is the one a request
  arrived on rather than `http://localhost:{port}`. A shell reachable from
  other machines should set `public_url`.

### Modules

- A manifest may declare `ui` on a panel or a navigation entry, an `assets`
  prefix, and `routes` for reads and writes (HLIN-S-0001).
- The shell serves a module's files from its own origin under `/m/`, each
  under a CSP that lets it reach nothing but its own assets, compressed once
  and kept, and never follows a platform's redirect.
- Modules run in sandboxed frames with an opaque origin and talk to the page
  over a versioned `postMessage` bridge (HLIN-S-0007): context, theme,
  requests, parameters, navigation, notices, and changes both ways.
- A module's requests reach its own platform through `/p/`, under the
  prefixes it declared, as the viewer, with writes carrying a token bound to
  the method and path (`htm`, `htu`) and an idempotency key, never retried
  (HLIN-A-0013).
- Streamed reads, with credit so nothing buffers without bound.
- A frame budget of twelve per surface, with `suspend` and `state` so a module
  scrolled away keeps what it held.
- Platform pages open inside the shell at `/page/{platform}/…`.
- A platform that stops answering dims its panels after three of the shell's
  own refusals, and they recover by themselves when it returns.
- New crates: `hlin-bridge` (the messages) and `hlin-module` (the SDK a
  Leptos module is built with). The SDK warns in debug builds when a module
  holds the main thread.

### Identity

- `oidc` sessions carry the person's email to platforms in the token.
- A debug build may sign in against a local identity provider over plain
  http; a release build still requires https.
- The event stream signs every resubscribe afresh, so a platform restarted
  after its token has expired is followed again.

### The shell

- Time controls appear only on a surface with a panel that wants them.
- Limits for modules are configuration (`[modules.limits]`), per platform.

### Samples and demos

- `hlin-sample-checklist` and `hlin-sample-feed`: platforms people change,
  each with its own rules, its own module, and its own words for a refusal.
- `angreal demo up --with collab`: sign in through Dex as Alice, Bob or Carol
  and see each other's changes without a reload.
- `angreal demo up --with twenty`, and `--with twenty-compose`: twenty
  platforms on one surface, each serving its own UI at `/` and Hlin under
  `/hlin`, each module a re-export of its UI's components; the second as
  twenty containers with a release shell and Dex.

### Known

- A module that holds its main thread can freeze the page outside full
  Chromium, where frames share the page's process. Accepted for this release
  and documented (HLIN-S-0007).

## [0.0.1] — 2026-09-08

First alpha. Everything below is new, so this is a description of what the
release *is* rather than of what changed in it.

Alpha means the shell runs, the contracts are enforced, and the shape is
settled enough to build against — not that any of it is stable. Every version
number here can move, including the ones a platform declares.

### The shell

- Reads a manifest from each configured platform at `.well-known/hlin.json`,
  offers its panels, and serves a surface over server-sent events.
- Enforces the contract at runtime: a content hash plus semver, so a platform
  that ships a breaking change without a major bump is caught and recorded
  rather than silently believed (HLIN-A-0002).
- Degrades per panel. A platform that is unreachable, refuses a viewer, answers
  with something unusable, or withdraws a panel costs that panel and nothing
  else.
- Deduplicates upstream requests per principal, so ten people watching one
  wallboard cost what one person costs.
- Remembers contracts and layouts in Postgres, so a breaking change shipped
  across a restart is still caught.

### Composition

- Surfaces are composed by the people who use them: pick panels from any
  platform, arrange them, and the arrangement is theirs.
- Layouts are personal or published, and sharing is read-only with fork to
  edit (HLIN-A-0007).
- One time picker drives every panel on a surface.

### Views and design systems

- Six view kinds and five envelopes, with an acceptance matrix: a panel
  declares what its data *is*, and a viewer may draw it any way that accepts
  that shape (HLIN-A-0003).
- The shell owns no design system. A front end is built by choosing a design
  pack and mounting `hlin-ui`; three are included, drawn by different packs.
- A platform may name a component its design system has and the vocabulary does
  not. A pack that does not recognise it draws the declared kind instead, so
  naming one can never make a panel undrawable.
- Components can talk back, within a closed vocabulary: a click can set a
  parameter or move the whole surface's time range, and nothing else.

### Identity

- Four authenticator strategies: `anonymous`, `trusted-header`, `oidc` with
  sessions in Postgres, and `dev` (refused in release builds).
- `anonymous`, so an identity provider is not required to run Hlin
  (HLIN-A-0012). Nobody signs in; every visitor gets their own identity from a
  cookie the shell sets, because a surface is keyed by its viewer and one
  shared anonymous principal would have a single click move everybody else's
  charts. A shell using it refuses every write, and the front end stops
  offering Edit rather than failing at Save — that refusal is what makes
  anonymity safe rather than merely convenient, and it is not a separate
  setting, because `anonymous` plus writes is `dev`. An open instance shows
  what has been published; compose against the same database from a shell with
  an authenticator.
- Four credentialer strategies for what the shell sends a platform:
  `forward-session`, `hlin-token`, `static-bearer`, and `none` for a platform
  that is open and asks for nothing.
- Authentication is an extractor, so a handler that needs a principal says so
  in its signature and cannot be written without one — and a handler that
  *changes* something asks for a second one, so the read-only refusal cannot be
  forgotten on a route added later.

### Freshness

- A panel declares how often its data is worth refetching; the shell clamps it
  (HLIN-A-0009).
- A platform may declare an event stream and report when a panel's data
  changed. The shell subscribes, once per platform, and keeps polling
  underneath at a relaxed interval — so a stream that is absent, broken, or
  lying cannot make the shell worse than polling alone (HLIN-A-0011).

### Packaging

- A container image at `ghcr.io/colliery-io/hlin`, carrying the shell and a
  front end together. This is the artefact to deploy.
- A Helm chart at `oci://ghcr.io/colliery-io/charts/hlin`, which brings a
  Postgres by default so that `helm install` produces something that can do
  what Hlin is for. It refuses rather than renders what would fail quietly:
  `dev` auth, an unacknowledged `trusted-header`, replicas without a shared
  signing key, no database at all, `oidc` without a public URL or a client
  secret, and two trust bundles where only one can be mounted. Each mirrors a
  refusal the shell makes, for the reason the shell makes it.
- `database_url_env`, so a connection string can come from the environment
  rather than from a file that then has to be treated as a secret. A named
  variable that is absent is refused at startup rather than leaving the shell
  running with no database, which looks identical to not having configured one.
- `bind`, so the shell can listen somewhere other than loopback. It could not
  before, which made it unreachable in a container.
- `ca_bundle`, naming certificate authorities to trust on top of the host's
  own. Merged with the host store rather than replacing it, so a deployment
  with platforms on an internal CA and an identity provider on a public one
  needs no choice between them. It reaches every outbound connection — every
  platform, every stream, and the identity provider — because the clients are
  now built in one place rather than four. A bundle that cannot be read, or
  that holds no certificates, is refused at startup: trusting nothing extra
  fails later against every platform at once and looks like an outage.
  `config.caBundle` in the chart mounts one from a value, a ConfigMap or a
  Secret.
- `config.frontendImage`, so a deployment draws its panels with its own design
  pack without rebuilding Hlin. An init container copies that image's `dist`
  over the front end the shell image was built with, which keeps the shell
  image upstream's — a fix to it is a tag bump rather than your rebuild.
- The examples name Hlin's crates by version, from crates.io, the way anybody
  outside this repository writes them. A `[patch.crates-io]` table resolves
  them to the source next door while working here, so a change to `hlin-ui`
  still reaches the demo and the browser suite.
- The crates are published to crates.io, in dependency order, by the release
  workflow. Four inter-crate dependencies carried a path with no version, which
  made every crate above them unpublishable; nothing had ever run
  `cargo publish --dry-run` to find out.
- Binaries for linux-x86_64, linux-aarch64 and darwin-aarch64, attached to the
  release.

### Unreleased

- **`hlin-ui` puts its own stylesheet on the page.** It shipped in the crate but
  nothing could reach it: the examples here linked it by a relative path into
  the source tree, and a consumer has no path into their registry cache. A front
  end built by following the README rendered every panel unstyled and stacked in
  a column, with nothing to say what was wrong. `APP_CSS` is now public and
  `App` injects it. Found by building the documented front end from scratch and
  deploying it.
- **`hlin-sample-platform` takes `--bind`.** It listened on loopback with no way
  to change that, so it could not be containerised at all — it started, logged
  that it was listening, looked healthy, and was reachable by nothing. The same
  defect the shell had before `bind`.

- **No vendored source and no path dependencies outside the workspace.**
  Aurora's `hlin` feature is upstream and released as `colliery-io-aurora`
  0.2.0, so `vendor/aurora-leptos` is gone and the examples take it from
  crates.io. The feature is additive and off by default: Aurora's own default
  build compiles no Hlin dependency and does not know Hlin exists.

- **Breaking, chart only.** The shell's pods and Service now carry
  `app.kubernetes.io/component: shell`, which the Postgres half has had from
  the start. Without it the shell's Service selected on `name` alone and
  matched the database too: routing survived only because a Service drops a
  pod with no matching named port, and everything resolving the selector
  directly did not — `kubectl port-forward svc/hlin` opened a tunnel to
  Postgres. A Deployment's selector is immutable, so an existing release must
  be uninstalled rather than upgraded. Found by installing the chart into a
  real cluster, which nothing had done: `helm template` cannot see it.

### Fixed by the first release

- **The image was amd64 only.** A single build on the runner that happened to
  be amd64, tagged directly, so `docker pull` on an arm64 node or an Apple
  Silicon laptop answered "no matching manifest". Now built natively on both
  architectures and joined into one manifest — emulation would have made a
  build that compiles Rust twice, once native and once to wasm, take hours.
- The release job attached every artifact in the run, which included the
  `.dockerbuild` build record `build-push-action` uploads on its own. It
  refused to extract and failed the job; had it succeeded it would have been
  offered as a download.
- The crates job asked crates.io whether a version was already published
  without a User-Agent, which crates.io refuses — so it answered "no" for
  everything and the re-run safety it existed for was never once true.
  crates.io also rate-limits new crates, which a workspace this size hits on
  its first release: five went through and the sixth came back 429.

### Fixed before anybody hit them

- The chart asked for an image tag the workflow never pushed. The chart job
  strips the `v` from the git tag and the image job did not, while `image.tag`
  defaults to the chart's appVersion — so the first `helm install` anybody ran
  would have been an ImagePullBackOff. `angreal version verify` now checks that
  the tag the chart resolves is one the workflow pushes, and also tracks
  `Chart.yaml`, which no version command had ever touched.
- A default install's notes claimed no database was configured while the chart
  was busy provisioning one, and said the shell would "run and warn" when a
  release build refuses.

### Known limitations

- **The release tarballs are the binary alone.** One serves the API and has
  nothing to look at; building a front end needs the repository, `trunk` and
  the wasm toolchain. Use the image.
- Postgres is required, and a release build refuses to start without it. The
  in-memory store is a test double (HLIN-A-0006), and falling back to it lost
  every view anybody composed on the next restart — the success condition
  failing quietly, which is worse than failing to start.
- Nothing is published to crates.io.
