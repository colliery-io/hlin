// The options route: what a platform will accept for a panel's parameter.
//
// The shell's own controls read it. The shell draws no platform data
// (HLIN-A-0017), so the tests of a design pack's filter and brush are gone;
// what is left checks the route itself.

const { test, expect } = require('@playwright/test');
const { freshLayout, discardLayout, asPanels } = require('./helpers');

/** A panel with a parameter whose choices the platform lists. */
const FACETED = 'throughput-faceted';

test.describe('the options of a parameter', () => {
  let layout;
  let platform;

  test.beforeEach(async ({ request }) => {
    const catalog = await (await request.get('/api/panels')).json();
    const found = catalog
      .flatMap((entry) => entry.panels.map((panel) => ({ ...panel, platform: entry.id })))
      .find((panel) => panel.key === FACETED);

    test.skip(!found, 'no platform here offers a faceted panel');
    platform = found.platform;

    layout = await freshLayout(request, 'Filtered in place');
    await request.put(`/api/layouts/${layout}`, {
      data: {
        title: 'Filtered in place',
        visibility: 'personal',
        items: asPanels([
          {
            platform_id: platform,
            panel_key: FACETED,
            selections: {},
            position: { x: 0, y: 0, w: 8, h: 5 },
          },
        ]),
      },
    });
  });

  test.afterEach(async ({ request }) => {
    await discardLayout(request, layout);
    layout = null;
  });

  test('the shell fetches what a platform will accept', async ({
    request,
  }) => {
    // The half that flows in. Before this route existed the control was a text
    // box, because nothing had ever read the options endpoint a platform
    // declared.
    const answer = await request.get(`/api/options/${platform}/${FACETED}/cluster`);
    expect(answer.ok()).toBeTruthy();

    const { choices } = await answer.json();
    expect(choices.length).toBeGreaterThan(1);
    for (const choice of choices) {
      expect(choice.value).toBeTruthy();
    }
  });

  test('will not fetch a URL it was handed', async ({ request }) => {
    // The route takes a platform, a panel and a control, and looks the address
    // up in the manifest it already holds. Naming a panel that does not exist
    // is refused rather than answered, which is what keeps this from being a
    // proxy for the shell's own credential.
    const invented = await request.get(`/api/options/${platform}/not-a-panel/cluster`);
    expect(invented.status()).toBe(404);

    const nowhere = await request.get('/api/options/not-a-platform/x/y');
    expect(nowhere.status()).toBe(404);
  });
});
