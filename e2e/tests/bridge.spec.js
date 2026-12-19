// What a module and the surface around it tell each other, once it is mounted.
//
// The module is the sample platform's hand-written probe
// (crates/hlin-sample-platform/ui/probe), which shows on its own page
// everything the shell's page tells it, and has a button for everything it can
// ask. So each claim here is read off the module's side of the bridge: the
// context it was told, the parameter it set surviving a reload, the notice it
// asked for drawn as its platform's, the budget taking its frame and handing
// back what it kept, and a change it reported reaching the same module in
// another person's browser.
//
// Pack-agnostic: every assertion is on the shell's own markup or inside the
// module's frame, so it runs whichever demo flavour is up.

const { test, expect } = require('@playwright/test');
const { freshLayout, discardLayout, openSurface, settled, shot, asPanels, panelsOf } = require('./helpers');

test.describe.configure({ mode: 'serial' });

const PLATFORM = 'orebank';

/** A layout of these panels, stacked or placed as given. */
async function layoutOf(request, title, panels) {
  const id = await freshLayout(request, title);
  const current = await (await request.get(`/api/layouts/${id}`)).json();
  current.items = asPanels(panels.map(([key, position]) => ({
    platform_id: PLATFORM,
    panel_key: key,
    position,
  })));
  const written = await request.put(`/api/layouts/${id}`, { data: current });
  expect(written.ok()).toBeTruthy();
  return id;
}

/** The colour `role` resolves to on the page, as the browser computes it. */
const resolved = (page, role) =>
  page.evaluate((role) => {
    const probe = document.createElement('span');
    probe.style.display = 'none';
    probe.style.color = `var(${role})`;
    document.body.append(probe);
    const colour = getComputedStyle(probe).color;
    probe.remove();
    return colour;
  }, role);

const byKey = (page, key) => page.locator(`section.panel[data-panel="${PLATFORM}/${key}"]`);
const inside = (panel) => panel.frameLocator('iframe');

test.describe('a module told where it is, asking for things', () => {
  let layoutId;

  test.beforeAll(async ({ request }) => {
    layoutId = await layoutOf(request, 'Module context', [
      ['module-context', { x: 0, y: 0, w: 6, h: 14 }],
      ['module-only', { x: 6, y: 0, w: 6, h: 14 }],
      // Below both, off the first screen, so going to it is a visible move.
      ['module-probe', { x: 0, y: 14, w: 6, h: 6 }],
    ]);
  });

  test.afterAll(async ({ request }) => {
    await discardLayout(request, layoutId);
  });

  test('context follows the time picker into a module, with only its declared parameters', async ({
    page,
  }) => {
    await openSurface(page, layoutId);
    const context = byKey(page, 'module-context');
    await expect(context).toHaveAttribute('data-module', 'ready', { timeout: 20_000 });

    // The picker's default hour, from `init`.
    await expect(inside(context).locator('#range')).toHaveText('60 minutes');
    await expect(inside(context).locator('#params')).toHaveText('{}');
    const before = Number(await inside(context).locator('#generation').textContent());

    // Moved in the chrome: told as `context`, with the generation that asked.
    await page.locator('.bar .picker button', { hasText: '15m' }).click();
    await expect(inside(context).locator('#range')).toHaveText('15 minutes');
    await expect
      .poll(async () => Number(await inside(context).locator('#generation').textContent()))
      .toBeGreaterThan(before);

    await page.locator('.bar .picker button', { hasText: '24h' }).click();
    await expect(inside(context).locator('#range')).toHaveText('1440 minutes');
  });

  test('a module is sent the theme the page is drawn in', async ({ page }) => {
    await openSurface(page, layoutId);
    const context = byKey(page, 'module-context');
    await expect(context).toHaveAttribute('data-module', 'ready', { timeout: 20_000 });

    // The chrome's eleven colour roles, as the page resolves them (the
    // shell's defaults, or a theme), and the scheme the page actually reads
    // as. Each is sent as the colour the page resolves it to, whatever the
    // stylesheet wrote to get there.
    await expect(inside(context).locator('#theme')).toHaveText(/^(light|dark), 11 tokens$/);
    const accent = await resolved(page, '--hlin-accent');
    expect(accent).toMatch(/^rgba?\(/);
    await expect(inside(context).locator('#theme')).toHaveAttribute('data-accent', accent);
  });

  test('with no theme, the shell gives each colour a default, light and dark', async ({ page }) => {
    for (const [scheme, surface, order] of [
      ['light', 'rgb(248, 249, 250)', 231],
      ['dark', 'rgb(16, 18, 20)', 232],
    ]) {
      await page.emulateMedia({ colorScheme: scheme });
      // The theme is configuration (`[brand] theme`); the default demo has none.
      await page.goto(`/s/${layoutId}`);
      await page.locator('header.bar').waitFor({ state: 'visible' });
      const themed = await page.evaluate(
        () => getComputedStyle(document.documentElement).getPropertyValue('--bg').trim() !== '',
      );
      test.skip(themed, 'this front end has a theme');

      // Every role has a value, from the shell's own stylesheet.
      for (const role of [
        '--hlin-surface', '--hlin-raised', '--hlin-border', '--hlin-text', '--hlin-dim',
        '--hlin-faint', '--hlin-accent', '--hlin-on-accent', '--hlin-good', '--hlin-warn',
        '--hlin-bad',
      ]) {
        expect(await resolved(page, role), role).toMatch(/^rgba?\(/);
      }
      expect(await resolved(page, '--hlin-surface')).toBe(surface);
      await expect(page.locator('body')).toHaveCSS('background-color', surface);

      // And a module is told the same colours, and the scheme.
      const context = byKey(page, 'module-context');
      await expect(context).toHaveAttribute('data-module', 'ready', { timeout: 20_000 });
      const theme = inside(context).locator('#theme');
      await expect(theme).toHaveText(new RegExp(`^${scheme}, 11 tokens$`));
      await expect(theme).toHaveAttribute('data-accent', await resolved(page, '--hlin-accent'));
      await shot(page, order, `default-${scheme}`);
    }
  });

  test("a module follows the shell's light, dark and system switch, and the choice outlives a reload", async ({
    page,
  }) => {
    // The switch is the shell's (HLIN-A-0017), with a theme or without one.
    // The system prefers light here, so `system` shows light.
    await page.emulateMedia({ colorScheme: 'light' });
    await page.goto(`/s/${layoutId}`);
    await page.locator('header.bar').waitFor({ state: 'visible' });
    const context = byKey(page, 'module-context');
    await expect(context).toHaveAttribute('data-module', 'ready', { timeout: 20_000 });
    const toggle = page.locator('header.bar .scheme-switch');
    await expect(toggle.getByRole('button')).toHaveText(['Light', 'Dark', 'System']);
    const theme = inside(context).locator('#theme');

    for (const [choice, scheme, order] of [
      ['Dark', 'dark', 233],
      ['Light', 'light', 234],
      ['Dark', 'dark', 237],
    ]) {
      await toggle.getByRole('button', { name: choice }).click();
      await expect(page.locator('html')).toHaveAttribute('data-theme', scheme);
      await expect(toggle.getByRole('button', { name: choice })).toHaveAttribute('aria-pressed', 'true');
      // The chrome, drawn in the roles, and the module in its frame, told the
      // same colours without a reload.
      const surface = await resolved(page, '--hlin-surface');
      await expect(page.locator('body')).toHaveCSS('background-color', surface);
      await expect(theme).toHaveText(new RegExp(`^${scheme}, 11 tokens$`));
      await expect(theme).toHaveAttribute('data-accent', await resolved(page, '--hlin-accent'));
      await shot(page, order, `scheme-${scheme}`);
    }

    await page.reload();
    await page.locator('header.bar').waitFor({ state: 'visible' });
    await expect(page.locator('html')).toHaveAttribute('data-theme', 'dark');
    await expect(toggle.getByRole('button', { name: 'Dark' })).toHaveAttribute(
      'aria-pressed',
      'true',
    );
    await expect(context).toHaveAttribute('data-module', 'ready', { timeout: 20_000 });
    await expect(theme).toHaveText(/^dark, 11 tokens$/);

    // System: no `data-theme`, and the page follows the system again.
    await toggle.getByRole('button', { name: 'System' }).click();
    await expect(page.locator('html')).not.toHaveAttribute('data-theme', /.*/);
    await expect(theme).toHaveText(/^light, 11 tokens$/);
    await page.reload();
    await expect(page.locator('html')).not.toHaveAttribute('data-theme', /.*/);
    await expect(toggle.getByRole('button', { name: 'System' })).toHaveAttribute(
      'aria-pressed',
      'true',
    );
  });

  test('set-param from a module is stored with the layout, and sticks after a reload', async ({
    page,
  }) => {
    await openSurface(page, layoutId);
    const context = byKey(page, 'module-context');
    await expect(context).toHaveAttribute('data-module', 'ready', { timeout: 20_000 });

    await inside(context).locator('#choose').click();
    const chosen = JSON.stringify({ cluster: [`${PLATFORM}-lab`] });
    await expect(inside(context).locator('#params')).toHaveText(chosen);
    await settled(page);

    // Where the chrome's own control would have put it.
    const stored = await (await page.request.get(`/api/layouts/${layoutId}`)).json();
    const panel = panelsOf(stored).find((p) => p.panel_key === 'module-context');
    expect(panel.selections).toEqual({ cluster: [`${PLATFORM}-lab`] });

    await page.reload();
    await page.locator('header.bar').waitFor({ state: 'visible' });
    await expect(byKey(page, 'module-context')).toHaveAttribute('data-module', 'ready', {
      timeout: 20_000,
    });
    await expect(inside(byKey(page, 'module-context')).locator('#params')).toHaveText(chosen);

    // A panel that declares no such parameter cannot be given one.
    const only = byKey(page, 'module-only');
    await expect(only).toHaveAttribute('data-module', 'ready', { timeout: 20_000 });
    await inside(only).locator('#choose').click();
    await page.waitForTimeout(500);
    await settled(page);
    const after = await (await page.request.get(`/api/layouts/${layoutId}`)).json();
    expect(panelsOf(after).find((p) => p.panel_key === 'module-only').selections ?? {}).toEqual({});
  });

  test('set-range from a module moves the whole surface, picker included', async ({ page }) => {
    await openSurface(page, layoutId);
    const context = byKey(page, 'module-context');
    await expect(context).toHaveAttribute('data-module', 'ready', { timeout: 20_000 });
    await page.locator('.bar .picker button', { hasText: '6h' }).click();
    await expect(inside(context).locator('#range')).toHaveText('360 minutes');

    await inside(byKey(page, 'module-only')).locator('#fifteen').click();
    await expect(inside(context).locator('#range')).toHaveText('15 minutes');
    // The bar no longer claims a preset it is not showing.
    await expect(page.locator('.bar .picker button.active')).toHaveCount(0);
  });

  test('the time range is kept in the layout, and the surface opens at it', async ({ page }) => {
    await openSurface(page, layoutId);
    const context = byKey(page, 'module-context');
    await expect(context).toHaveAttribute('data-module', 'ready', { timeout: 20_000 });
    const sixHours = page.locator('.bar .picker button', { hasText: '6h' });
    await sixHours.click();

    // Written with the layout (HLIN-A-0017, point 5), relative as chosen.
    await expect
      .poll(async () => (await (await page.request.get(`/api/layouts/${layoutId}`)).json()).time_range)
      .toEqual({ last: { seconds: 21600 } });

    await page.reload();
    await expect(sixHours).toHaveClass(/active/);
    await expect(context).toHaveAttribute('data-module', 'ready', { timeout: 20_000 });
    await expect(inside(context).locator('#range')).toHaveText('360 minutes');
  });

  test('a notice is plain text, cut to length, labelled as the platform’s, in its own panel only', async ({
    page,
  }) => {
    await openSurface(page, layoutId);
    const context = byKey(page, 'module-context');
    await expect(context).toHaveAttribute('data-module', 'ready', { timeout: 20_000 });

    await inside(context).locator('#notice').click();
    const notice = context.locator('.module-notice');
    await expect(notice).toHaveAttribute('data-level', 'warning');
    await expect(notice.locator('.module-notice-from')).toHaveText('Orebank says');
    const text = await notice.locator('.module-notice-text').textContent();
    expect(text.startsWith('Sync paused. <b>Not markup</b> and on')).toBeTruthy();
    expect([...text].length).toBeLessThanOrEqual(140);
    expect(text.endsWith('…')).toBeTruthy();
    await expect(notice.locator('b')).toHaveCount(0);
    await expect(page.locator('.module-notice')).toHaveCount(1);
    await shot(page, 63, 'module-notice');
  });

  test('navigate brings a panel into view, and an unknown target is ignored and logged', async ({
    page,
  }) => {
    const warnings = [];
    page.on('console', (message) => warnings.push(message.text()));
    await openSurface(page, layoutId);
    const context = byKey(page, 'module-context');
    await expect(context).toHaveAttribute('data-module', 'ready', { timeout: 20_000 });

    const far = byKey(page, 'module-probe');
    await expect(far).not.toBeInViewport();
    await inside(context).locator('#goto').click();
    await expect(far).toBeInViewport();

    await page.evaluate(() => window.scrollTo(0, 0));
    await inside(context).locator('#nowhere').click();
    await expect.poll(() => warnings.some((text) => text.includes('no platform offers'))).toBe(true);
    await expect(page).toHaveURL(new RegExp(`/s/${layoutId}$`));
  });
});

test.describe('the frame budget', () => {
  let layoutId;
  const COUNT = 13;

  test.beforeAll(async ({ request }) => {
    layoutId = await layoutOf(
      request,
      'Thirteen modules',
      Array.from({ length: COUNT }, (_, index) => [
        'module-only',
        { x: 0, y: index * 4, w: 12, h: 4 },
      ]),
    );
  });

  test.afterAll(async ({ request }) => {
    await discardLayout(request, layoutId);
  });

  test('past twelve, the least recently seen frame out of view is unmounted and hands back its state', async ({
    page,
  }) => {
    await openSurface(page, layoutId);
    const panels = page.locator('section.panel');
    await expect(panels).toHaveCount(COUNT);
    const first = panels.nth(0);
    await expect(first).toHaveAttribute('data-module', 'ready', { timeout: 20_000 });
    await inside(first).locator('#note').fill('kept across the budget');

    // Down the surface a step at a time, so each panel comes near and mounts,
    // and the first leaves view before any other.
    const height = await page.evaluate(() => document.body.scrollHeight);
    for (let y = 0; y <= height; y += 250) {
      await page.evaluate((to) => window.scrollTo(0, to), y);
      await page.waitForTimeout(120);
    }
    const last = panels.nth(COUNT - 1);
    await expect(last).toHaveAttribute('data-module', 'ready', { timeout: 20_000 });

    // Twelve mounted, and the one gone is the first: seen longest ago.
    await expect(first.locator('iframe')).toHaveCount(0, { timeout: 5_000 });
    await expect(page.locator('section.panel iframe')).toHaveCount(12);
    await expect(last).toBeInViewport();
    await expect(last.locator('iframe')).toHaveCount(1);
    // One still mounted, scrolled out of view, was told so.
    await expect(inside(panels.nth(3)).locator('#visible')).toHaveText('no');
    await expect(inside(last).locator('#visible')).toHaveText('yes');

    // Back to the top: mounted again, a new handshake, and what it kept.
    for (let y = height; y >= 0; y -= 250) {
      await page.evaluate((to) => window.scrollTo(0, to), y);
      await page.waitForTimeout(60);
    }
    await page.evaluate(() => window.scrollTo(0, 0));
    await expect(first.locator('iframe')).toHaveCount(1, { timeout: 10_000 });
    await expect(first).toHaveAttribute('data-module', 'ready', { timeout: 20_000 });
    await expect(inside(first).locator('#restored')).toHaveText('kept across the budget');
    await expect(inside(first).locator('#note')).toHaveValue('kept across the budget');
    await expect(page.locator('section.panel iframe')).toHaveCount(12);
  });
});

// HLIN-T-0097 and HLIN-T-0098: at the budget, a panel coming into view waits
// while the frame chosen to make room is suspended. If that frame comes back
// into view before it has gone, it stays, and the panel waiting on it has to
// ask for room again; it used to wait, blank in view, until it next entered
// the viewport. On "Twenty" one scroll could do both at once, because the
// browser reports each panel's observers in no fixed order: the page chose a
// frame it had not yet heard was coming into view. `e2e twenty` and
// `twenty-measure` each failed about one run in eight that way, a panel in
// view `loading` with no frame.
//
// Made certain here, one step at a time. Every module on the page ignores
// `suspend`, which a module may, so the frame asked to go stays in the
// document until the shell's deadline. The surface is one tall panel, eleven
// short ones under it and, further down, the last, all the same module. Scrolled until the tall
// one is just out of view, twelve are mounted and the last is not near; the
// window made taller brings the last into view, and the tall one, the only
// frame out of view, is asked to go; scrolled back a little, the tall one's
// edge is in view again, and so is the last.
test.describe('the frame budget, a frame that stays', () => {
  const SHORT = { width: 1280, height: 800 };
  const TALL = { width: 1280, height: 1200 };
  let layoutId;

  test.use({ viewport: SHORT });

  test.beforeAll(async ({ request }) => {
    layoutId = await layoutOf(request, 'A frame that stays', [
      ['module-only', { x: 0, y: 0, w: 12, h: 9 }],
      ...Array.from({ length: 11 }, (_, index) => [
        'module-only',
        { x: 0, y: 9 + index, w: 12, h: 1 },
      ]),
      // Room between, taken by a panel with no frame: one the platform does
      // not offer, which says so in place.
      ['not-offered', { x: 0, y: 20, w: 12, h: 3 }],
      ['module-only', { x: 0, y: 23, w: 12, h: 6 }],
    ]);
  });

  test.afterAll(async ({ request }) => {
    await discardLayout(request, layoutId);
  });

  test('a panel waiting for room is mounted when the frame it waited on comes back into view', async ({
    page,
  }) => {
    await page.addInitScript(() => {
      if (window.top === window) return;
      window.addEventListener(
        'message',
        (event) => {
          if (event.data && event.data.type === 'suspend') {
            window.__suspendIgnored = true;
            event.stopImmediatePropagation();
          }
        },
        true,
      );
    });
    await openSurface(page, layoutId);
    const panels = byKey(page, 'module-only');
    await expect(panels).toHaveCount(13);
    const tall = panels.nth(0);
    const last = panels.nth(12);
    // Where each panel's frame goes, which is what the page watches.
    const frameBox = (panel) =>
      panel.locator('.module-frame').evaluate((element) => {
        const { top, bottom } = element.getBoundingClientRect();
        return { top: top + window.scrollY, bottom: bottom + window.scrollY };
      });
    const tallBox = await frameBox(tall);
    const eleventhBox = await frameBox(panels.nth(11));
    const lastBox = await frameBox(last);
    const away = tallBox.bottom + 10;
    const back = tallBox.bottom - 30;
    // The geometry the steps need, checked rather than assumed.
    expect(eleventhBox.bottom, 'the short ones in view').toBeLessThan(away + SHORT.height);
    expect(lastBox.top, 'the last not near').toBeGreaterThan(away + SHORT.height + 200);
    expect(lastBox.top, 'the last in view in the taller window').toBeLessThan(back + TALL.height);

    // The tall one out of view, twelve mounted and ready, and the last not.
    await page.evaluate((to) => window.scrollTo(0, to), away);
    await expect(page.locator('section.panel iframe')).toHaveCount(12, { timeout: 20_000 });
    for (let index = 0; index < 12; index += 1) {
      await expect(panels.nth(index)).toHaveAttribute('data-module', 'ready', { timeout: 20_000 });
    }
    await expect(last.locator('iframe')).toHaveCount(0);

    // The last comes into view, and the tall one is asked to go; then, well
    // inside the deadline, the tall one's edge comes back.
    await page.setViewportSize(TALL);
    await page.evaluate(async (to) => {
      const frame = () => new Promise((resolve) => requestAnimationFrame(resolve));
      await frame();
      await frame();
      window.scrollTo(0, to);
      await frame();
      await frame();
    }, back);
    const tallFrame = await (await tall.locator('iframe').elementHandle()).contentFrame();
    expect(
      await tallFrame.evaluate(() => window.__suspendIgnored === true),
      'the tall one was asked to suspend, and stayed',
    ).toBe(true);
    await expect(tall).toBeInViewport();
    await expect(last).toBeInViewport();

    // Nothing out of view is left to take, so the last is mounted past the
    // budget rather than left blank where a person is looking.
    await expect(last.locator('iframe'), 'the waiting panel is mounted').toHaveCount(1, {
      timeout: 5_000,
    });
    await expect(last).toHaveAttribute('data-module', 'ready', { timeout: 20_000 });
    await expect(tall.locator('iframe')).toHaveCount(1);
  });
});

test.describe('changes relayed to a platform’s modules', () => {
  let mine;
  let theirs;
  let pinned;

  test.beforeAll(async ({ request }) => {
    mine = await layoutOf(request, 'Relay, mine', [
      ['module-probe', { x: 0, y: 0, w: 6, h: 6 }],
      ['module-only', { x: 6, y: 0, w: 6, h: 14 }],
    ]);
    theirs = await layoutOf(request, 'Relay, theirs', [
      ['module-probe', { x: 0, y: 0, w: 6, h: 6 }],
    ]);
    pinned = await layoutOf(request, 'Relay, platform', [
      ['module-probe', { x: 0, y: 0, w: 6, h: 6 }],
      ['annotations', { x: 6, y: 0, w: 6, h: 8 }],
    ]);
  });

  test.afterAll(async ({ request }) => {
    await discardLayout(request, mine);
    await discardLayout(request, theirs);
    await discardLayout(request, pinned);
  });

  test('a module’s change reaches the same platform’s module in another browser, which refetches', async ({
    browser,
  }) => {
    const baseURL = test.info().project.use.baseURL;
    const one = await browser.newContext({ baseURL });
    const two = await browser.newContext({ baseURL });
    const here = await one.newPage();
    const there = await two.newPage();

    await openSurface(here, mine);
    await openSurface(there, theirs);
    const writer = byKey(here, 'module-probe');
    const beside = byKey(here, 'module-only');
    const reader = byKey(there, 'module-probe');
    for (const panel of [writer, beside, reader]) {
      await expect(panel).toHaveAttribute('data-module', 'ready', { timeout: 20_000 });
    }
    await expect(inside(reader).locator('#whoami')).toHaveAttribute('data-asked', '1');

    await inside(writer).locator('#wrote').click();

    // The other browser, on another surface: through the shell, and it asks
    // its platform again.
    const heard = inside(reader).locator('#changes');
    await expect(heard).toHaveAttribute('data-module', 'module-probe', { timeout: 10_000 });
    await expect(inside(reader).locator('#whoami')).toHaveAttribute('data-asked', '2');
    await expect(inside(reader).locator('#whoami')).toHaveText(/ on orebank \(200\)$/);

    // The module beside the writer heard it at once, from its own page, and
    // the writer was not told its own news.
    await expect(inside(beside).locator('#changes')).toHaveAttribute('data-module', 'module-probe');
    await expect(inside(writer).locator('#whoami')).toHaveAttribute('data-asked', '1');
    const writerHeard = await inside(writer).locator('#changes').getAttribute('data-module');
    expect(writerHeard).toBeNull();

    await one.close();
    await two.close();
  });

  test('a platform’s own event stream reaches its modules as a change', async ({ page }) => {
    await openSurface(page, pinned);
    const reader = byKey(page, 'module-probe');
    const notes = byKey(page, 'annotations');
    await expect(reader).toHaveAttribute('data-module', 'ready', { timeout: 20_000 });
    await expect(notes).toHaveAttribute('data-module', 'ready', { timeout: 20_000 });

    // A note pinned is the platform's one write. It says `changed` for
    // `annotations` on its event stream, and the shell relays that to every
    // module of the platform: the probe hears it from the platform.
    await inside(notes).locator('#note').fill(`relayed ${Date.now()}`);
    await inside(notes).locator('#pin').click();
    await expect(inside(reader).locator('#changes')).toHaveAttribute('data-platform', 'annotations', {
      timeout: 30_000,
    });
  });
});
