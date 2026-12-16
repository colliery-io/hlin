// Spike HLIN-T-0121: drives the stand-in shell in real browsers and writes
// what happened to results/. Usage: node run.js [interaction|memory|direct]...
const path = require('path');
const fs = require('fs');
const { execSync, spawn } = require('child_process');
const pw = require(path.join(__dirname, '..', '..', 'e2e', 'node_modules', 'playwright'));

const PORT = 8799;
const BASE = `http://127.0.0.1:${PORT}`;
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const median = (xs) => { const s = [...xs].sort((a, b) => a - b); return s.length ? s[Math.floor(s.length / 2)] : null; };

async function open(browser, query) {
  const context = await browser.newContext({ viewport: { width: 1280, height: 720 } });
  const page = await context.newPage();
  const errors = [];
  page.on('pageerror', (e) => errors.push(String(e)));
  page.on('console', (m) => { if (m.type() === 'error') errors.push(m.text().slice(0, 200)); });
  await page.goto(`${BASE}/?${query}`);
  try {
    await page.waitForFunction(() => window.__spike.ready(), null, { timeout: 15000 });
  } catch (error) {
    const seen = await page.evaluate(() => window.__log.map((e) => `${e.frame}:${e.type}`));
    throw new Error(`not ready: ${query} log ${JSON.stringify(seen)} errors ${JSON.stringify(errors)}`);
  }
  return { context, page, errors };
}
const log = (page) => page.evaluate(() => window.__log);
const frameOf = (page, platform, panel, mode) =>
  page.frames().find((f) => f.url().includes(`/m/${platform}/`) && (mode === 'platform' || f.parentFrame() && f.url() && true) && f !== page.mainFrame() && (mode === 'platform' || f._panel === panel));

// In panel mode several frames share one URL, so find a panel's frame by what it drew.
async function frameFor(page, id) {
  for (let tries = 0; tries < 40; tries++) {
    for (const frame of page.frames()) {
      if (frame === page.mainFrame()) continue;
      if (await frame.locator(`[data-panel="${id}"]`).count()) return frame;
    }
    await sleep(50);
  }
  throw new Error(`no frame draws ${id}`);
}
async function centre(page, id, selector) {
  const frame = await frameFor(page, id);
  const box = await frame.locator(`[data-panel="${id}"] ${selector}`).boundingBox();
  return { x: box.x + box.width / 2, y: box.y + box.height / 2, box };
}
async function clickIn(page, id, selector) {
  const at = await centre(page, id, selector);
  await page.mouse.click(at.x, at.y);
  await sleep(120);
  return at;
}
async function misalignment(page) {
  let worst = 0;
  for (const p of await page.evaluate(() => window.__spike.panels())) {
    const body = await page.locator(`[data-id="${p.id}"] .body`).boundingBox();
    const drawn = await (await frameFor(page, p.id)).locator(`[data-panel="${p.id}"]`).boundingBox();
    for (const k of ['x', 'y', 'width', 'height']) worst = Math.max(worst, Math.abs(body[k] - drawn[k]));
  }
  return worst;
}

async function interaction(name, type, mode) {
  const out = { browser: name, mode, checks: {} };
  const check = (key, ok, detail) => { out.checks[key] = { ok: Boolean(ok), ...(detail !== undefined ? { detail } : {}) }; };
  const browser = await type.launch(name === 'chromium-full' ? { channel: 'chromium' } : {});
  try {
    // --- hit testing: A1 B1 A2 in one row
    let { context, page, errors } = await open(browser, `mode=${mode}&order=ABA`);
    out.frames = await page.evaluate(() => window.__spike.frames());
    for (const id of ['A1', 'B1', 'A2']) {
      const before = (await log(page)).length;
      await clickIn(page, id, '.plus');
      const got = (await log(page)).slice(before).filter((e) => e.type === 'clicked');
      check(`click reaches ${id}`, got.length === 1 && got[0].panel === id && got[0].from === id[0], got);
    }
    for (const id of ['A1', 'B1', 'A2']) {
      const before = (await log(page)).length;
      await page.locator(`[data-id="${id}"] .chrome-btn`).click();
      const got = (await log(page)).slice(before);
      check(`chrome button of ${id}`, got.some((e) => e.type === 'shell-click' && e.panel === id));
    }
    {
      const panels = await page.evaluate(() => window.__spike.panels());
      const grid = await page.locator('#grid').boundingBox();
      const a1 = panels.find((p) => p.id === 'A1');
      const before = (await log(page)).length;
      await page.mouse.click(grid.x + a1.left + a1.width + 4, grid.y + a1.top + a1.height / 2);
      await sleep(100);
      check('click in the gap reaches the grid', (await log(page)).slice(before).some((e) => e.type === 'shell-click' && e.target === 'grid'));
    }
    {
      // A shell menu laid over B1's + button takes the click; B1 does not.
      const at = await centre(page, 'B1', '.plus');
      await page.locator('#menu-btn').click();
      await page.evaluate(({ x, y }) => {
        const menu = document.getElementById('menu');
        menu.style.left = `${x - 40}px`; menu.style.top = `${y - 40}px`;
        menu.addEventListener('click', () => window.__log.push({ type: 'shell-click', target: 'menu' }));
      }, at);
      const before = (await log(page)).length;
      await page.mouse.click(at.x, at.y);
      await sleep(120);
      const got = (await log(page)).slice(before);
      check('a shell overlay covers a panel', got.some((e) => e.target === 'menu') && !got.some((e) => e.type === 'clicked'), got);
      await page.evaluate(() => { document.getElementById('menu').hidden = true; });
    }
    // --- typing
    for (const id of ['A2', 'B1']) {
      const before = (await log(page)).length;
      await clickIn(page, id, '.text');
      await page.keyboard.type('hello');
      await sleep(150);
      const typed = (await log(page)).slice(before).filter((e) => e.type === 'typed');
      check(`typing reaches ${id}`, typed.length && typed.at(-1).value === 'hello' && typed.every((e) => e.panel === id), typed.at(-1));
    }
    // --- keyboard order
    {
      await page.locator('#menu-btn').focus();
      const before = (await log(page)).length;
      const name = (e) => (e.type === 'shell-focus' ? `shell:${e.panel || e.target}` : `${e.panel}.${e.what}`);
      const stops = async (from) => (await log(page)).slice(from).filter((e) => e.type === 'shell-focus' || e.type === 'focused').map(name);
      // Press until the keyboard is on the last control of the last panel.
      for (let i = 0; i < 40 && (await stops(before)).at(-1) !== 'A2.input'; i++) { await page.keyboard.press('Tab'); await sleep(120); }
      const forward = await stops(before);
      const expected = ['A1', 'B1', 'A2'].flatMap((id) => [`shell:${id}`, `${id}.minus`, `${id}.plus`, `${id}.input`]);
      check('Tab follows the grid', JSON.stringify(forward) === JSON.stringify(expected), { forward, expected });
      const mark = (await log(page)).length;
      for (let i = 0; i < 20 && (await stops(mark)).length < 5; i++) { await page.keyboard.press('Shift+Tab'); await sleep(120); }
      const back = (await stops(mark)).slice(0, 5);
      out.tab = { forward, back };
      const expectedBack = ['A2.plus', 'A2.minus', 'shell:A2', 'B1.input', 'B1.plus'];
      check('Shift+Tab goes back along the grid', JSON.stringify(back) === JSON.stringify(expectedBack), { back, expectedBack });
    }
    out.errors = errors;
    await context.close();

    // --- scrolling: twelve panels, four rows
    ({ context, page, errors } = await open(browser, `mode=${mode}&order=ABABABABABAB`));
    {
      const at = await centre(page, 'B1', 'ul');
      await page.mouse.move(at.x, at.y);
      await page.mouse.wheel(0, 400);
      await sleep(500);
      const y = await page.evaluate(() => window.scrollY);
      check('the wheel over a panel scrolls the page', y > 100, { scrollY: y });
      const before = (await log(page)).length;
      await clickIn(page, 'B5', '.plus');
      const got = (await log(page)).slice(before).filter((e) => e.type === 'clicked');
      check('a click after scrolling reaches the panel under it', got.length === 1 && got[0].panel === 'B5', got);
      check('panels sit in their bodies after scrolling', (await misalignment(page)) <= 1, { px: await misalignment(page) });
    }
    await context.close();
    ({ context, page, errors } = await open(browser, `mode=${mode}&order=ABABABABABAB&list=40`));
    {
      const at = await centre(page, 'B1', 'h2');
      await page.mouse.move(at.x, at.y + 60);
      await page.mouse.wheel(0, 200);
      await sleep(500);
      const frame = await frameFor(page, 'B1');
      const inner = await frame.locator('[data-panel="B1"]').evaluate((el) => el.scrollTop);
      const y = await page.evaluate(() => window.scrollY);
      check('a panel with long content scrolls itself first', inner > 50 && y === 0, { inner, scrollY: y });
    }
    await context.close();

    // --- drag and resize: A1 at column 0, B1 at 4, columns 8 to 11 free
    ({ context, page, errors } = await open(browser, `mode=${mode}&order=AB`));
    {
      const handle = await page.locator('[data-id="A1"] .handle').boundingBox();
      const grid = await page.locator('#grid').boundingBox();
      const from = { x: handle.x + handle.width / 2, y: handle.y + handle.height / 2 };
      const old = await centre(page, 'A1', '.plus');
      const dx = (grid.width / 12) * 8;
      await page.mouse.move(from.x, from.y);
      await page.mouse.down();
      let mid = 0;
      for (let i = 1; i <= 16; i++) {
        await page.mouse.move(from.x + (dx * i) / 16, from.y + 6);
        if (i === 8) { await sleep(150); mid = await misalignment(page); }
      }
      await page.mouse.up();
      await sleep(300);
      check('a panel follows its body while it is dragged', mid <= 1, { px: mid });
      const drop = (await log(page)).filter((e) => e.type === 'shell-drop').at(-1);
      check('the drop lands on column 8', drop && drop.x === 8, drop);
      check('panels sit in their bodies after a drag', (await misalignment(page)) <= 1, { px: await misalignment(page) });
      let before = (await log(page)).length;
      await clickIn(page, 'A1', '.plus');
      check('the dragged panel takes clicks where it now is', (await log(page)).slice(before).some((e) => e.type === 'clicked' && e.panel === 'A1'));
      before = (await log(page)).length;
      await page.mouse.click(old.x, old.y);
      await sleep(120);
      const got = (await log(page)).slice(before);
      check('where it was now belongs to the grid', got.some((e) => e.target === 'grid') && !got.some((e) => e.type === 'clicked'), got);
      // resize
      const corner = await page.locator('[data-id="A1"] .resize').boundingBox();
      await page.mouse.move(corner.x + 7, corner.y + 7);
      await page.mouse.down();
      for (let i = 1; i <= 8; i++) await page.mouse.move(corner.x + 7 + 2 * i, corner.y + 7 + 12 * i);
      await page.mouse.up();
      await sleep(300);
      const resized = (await log(page)).filter((e) => e.type === 'shell-drop' && e.kind === 'resize').at(-1);
      check('the resize corner works over a frame', resized && resized.h > 6, resized);
      check('panels sit in their bodies after a resize', (await misalignment(page)) <= 1, { px: await misalignment(page) });
      const lat = await page.evaluate(() => window.__latency);
      out.layoutLatencyMs = { n: lat.length, median: median(lat), max: Math.max(...lat) };
    }
    out.errors = [...(out.errors || []), ...errors];
    await context.close();
  } finally {
    await browser.close();
  }
  out.failed = Object.entries(out.checks).filter(([, v]) => !v.ok).map(([k]) => k);
  return out;
}

function processes(marker) {
  const rows = execSync('ps -axo pid=,ppid=,rss=,command=', { maxBuffer: 1 << 26 }).toString().split('\n').map((line) => {
    const m = line.trim().match(/^(\d+)\s+(\d+)\s+(\d+)\s+(.*)$/);
    return m ? { pid: +m[1], ppid: +m[2], rss: +m[3], command: m[4] } : null;
  }).filter(Boolean);
  // The browser is the process that carries the marker and whose parent does not.
  const marked = new Set(rows.filter((r) => r.command.includes(marker)).map((r) => r.pid));
  const root = rows.find((r) => marked.has(r.pid) && !marked.has(r.ppid) && !r.command.includes('--type='));
  if (!root) throw new Error('no browser process carries the marker');
  const kids = new Set([root.pid]);
  for (let grew = true; grew;) { grew = false; for (const r of rows) if (kids.has(r.ppid) && !kids.has(r.pid)) { kids.add(r.pid); grew = true; } }
  const mine = rows.filter((r) => kids.has(r.pid));
  const renderers = mine.filter((r) => r.command.includes('--type=renderer'));
  const mb = (list) => Math.round((list.reduce((s, r) => s + r.rss, 0) / 1024) * 10) / 10;
  return { totalMb: mb(mine), rendererMb: mb(renderers), renderers: renderers.length };
}

async function memory(channel) {
  const rows = [];
  const cases = [['none', '_']];
  for (const n of [1, 2, 5, 10]) for (const mode of ['panel', 'platform']) cases.push([mode, 'A'.repeat(n)]);
  cases.push(['panel', 'ABCDE'], ['platform', 'ABCDE'], ['panel', 'ABCDEABCDE'], ['platform', 'ABCDEABCDE']);
  // Every case once, then again, five times over: so a drift of the machine
  // does not look like a difference between cases.
  const all = new Map(cases.map((c) => [c.join(' '), []]));
  for (let run = 0; run < 5; run++) {
    for (const [mode, order] of cases) {
      const runs = all.get([mode, order].join(' '));
      {
      const marker = `--spike-marker=${Date.now()}${Math.random().toString(36).slice(2)}`;
      const browser = await pw.chromium.launch({ ...(channel ? { channel } : {}), args: [marker] });
      const page = await (await browser.newContext({ viewport: { width: 1280, height: 720 } })).newPage();
      await page.goto(`${BASE}/?mode=${mode === 'none' ? 'platform' : mode}&order=${order}&cols=2&rows=5`);
      if (mode !== 'none') await page.waitForFunction(() => window.__spike.ready(), null, { timeout: 15000 });
      await sleep(3000);
      runs.push({ ...processes(marker), frames: page.frames().length - 1 });
      await browser.close();
      }
    }
  }
  for (const [mode, order] of cases) {
    const runs = all.get([mode, order].join(' '));
    const spread = (xs) => `${Math.min(...xs)}–${Math.max(...xs)}`;
    const row = { mode, order, panels: order === '_' ? 0 : order.length, frames: runs[0].frames, renderers: median(runs.map((r) => r.renderers)),
      rendererMb: median(runs.map((r) => r.rendererMb)), totalMb: median(runs.map((r) => r.totalMb)), runs };
    rows.push(row);
    console.log(`  ${mode.padEnd(8)} ${order.padEnd(10)} frames ${String(row.frames).padStart(2)} renderers ${row.renderers}  renderer ${row.rendererMb} MB (${spread(runs.map((r) => r.rendererMb))})  all processes ${row.totalMb} MB`);
  }
  return rows;
}

async function direct(name, type) {
  const out = { browser: name, checks: {} };
  const check = (key, ok, detail) => { out.checks[key] = { ok: Boolean(ok), detail }; };
  const browser = await type.launch();
  const ask = async (page, platform, request) => {
    const id = Math.random().toString(36).slice(2);
    await page.evaluate(({ platform, request, id }) => window.__spike.call(platform, { ...request, id }), { platform, request, id });
    await page.waitForFunction((id) => window.__log.some((e) => e.type === 'result' && e.id === id), id, { timeout: 8000 });
    return page.evaluate((id) => window.__log.find((e) => e.type === 'result' && e.id === id), id);
  };
  try {
    for (const csp of ['direct', 'open']) {
      const { context, page } = await open(browser, `mode=platform&order=AB&module=probe/index.html&csp=${csp}`);
      const keyA = await page.evaluate(() => fetch('/key/A').then((r) => r.json()).then((j) => j.key));
      if (csp === 'direct') {
        const own = await ask(page, 'A', { url: `${BASE}/p/A/api/thing`, key: keyA });
        check('a module reads from its own platform with its key', own.status === 200, own);
        check('the call carries no session cookie', own.body && own.body.cookie === false, own.body);
        const write = await ask(page, 'A', { url: `${BASE}/p/A/api/thing`, key: keyA, method: 'POST' });
        check('a module writes to its own platform with its key', write.status === 200, write);
        const before = (await (await fetch(`${BASE}/seen`)).json()).length;
        const other = await ask(page, 'A', { url: `${BASE}/p/B/api/thing`, key: keyA });
        const after = (await (await fetch(`${BASE}/seen`)).json()).length;
        check('the CSP stops a call to another platform before it leaves the browser', Boolean(other.error) && after === before, other);
      } else {
        const other = await ask(page, 'A', { url: `${BASE}/p/B/api/thing`, key: keyA });
        check('without the CSP, the shell refuses the key for another platform', other.status === 403 && other.body.refusal === 'wrong_platform', other);
        const none = await ask(page, 'A', { url: `${BASE}/p/A/api/thing` });
        check('without a key the shell refuses', none.status === 401, none);
        const mint = await ask(page, 'A', { url: `${BASE}/key/B` });
        check('a frame cannot mint a key', Boolean(mint.error) || mint.status === 403, mint);
        // The module asks the browser to send the session cookie along.
        const greedy = await ask(page, 'A', { url: `${BASE}/p/A/api/thing`, credentials: 'include' });
        check('a call that asks for the cookie gets no answer', Boolean(greedy.error), greedy);
        const seen = await (await fetch(`${BASE}/seen`)).json();
        check('no request to the proxy carried the session cookie', seen.length > 0 && seen.every((r) => r.cookie === false), { requests: seen.length, origins: [...new Set(seen.map((r) => r.origin))], sites: [...new Set(seen.map((r) => r.site))], withCookie: seen.filter((r) => r.cookie) });
      }
      await context.close();
    }
  } finally {
    await browser.close();
  }
  out.failed = Object.entries(out.checks).filter(([, v]) => !v.ok).map(([k]) => k);
  return out;
}

(async () => {
  const what = process.argv.slice(2);
  const server = spawn('node', [path.join(__dirname, 'server.js')], { env: { ...process.env, PORT: String(PORT) }, stdio: 'ignore' });
  await sleep(600);
  const results = {};
  try {
    const browsers = [['chromium', pw.chromium], ['chromium-full', pw.chromium], ['firefox', pw.firefox], ['webkit', pw.webkit]].filter(([name]) => !process.env.ONLY || process.env.ONLY.split(',').includes(name));
    if (!what.length || what.includes('interaction')) {
      results.interaction = [];
      for (const [name, type] of browsers) for (const mode of ['panel', 'platform']) {
        let r;
        try { r = await interaction(name, type, mode); } catch (error) { r = { browser: name, mode, crashed: String(error).slice(0, 400) }; }
        const base = results.interaction.find((x) => x.browser === name && x.mode === 'panel');
        if (mode === 'platform' && r.checks && base && base.tab) {
          const same = JSON.stringify(base.tab) === JSON.stringify(r.tab);
          r.checks['the keyboard order is the same as with a frame per panel'] = { ok: same, detail: same ? undefined : { panel: base.tab, platform: r.tab } };
          r.failed = Object.entries(r.checks).filter(([, v]) => !v.ok).map(([k]) => k);
        }
        results.interaction.push(r);
        console.log(`${name} ${mode}: ${r.crashed ? 'CRASHED ' + r.crashed : r.failed.length ? 'FAILED ' + r.failed.join('; ') : 'all ' + Object.keys(r.checks).length + ' hold'}`);
      }
    }
    if (!what.length || what.includes('direct')) {
      results.direct = [];
      for (const [name, type] of browsers.filter(([name]) => name !== 'chromium-full')) {
        let r;
        try { r = await direct(name, type); } catch (error) { r = { browser: name, crashed: String(error).slice(0, 400) }; }
        results.direct.push(r);
        console.log(`direct ${name}: ${r.crashed ? 'CRASHED ' + r.crashed : r.failed.length ? 'FAILED ' + r.failed.join('; ') : 'all ' + Object.keys(r.checks).length + ' hold'}`);
      }
    }
    if (!what.length || what.includes('memory')) {
      console.log('memory, headless shell:');
      results.memoryHeadlessShell = await memory(null);
    }
    if (what.includes('memory-full')) {
      console.log('memory, full Chromium:');
      results.memoryFull = await memory('chromium');
    }
  } finally {
    server.kill();
  }
  const file = path.join(__dirname, 'results', `${(what[0] || 'all')}-${Date.now()}.json`);
  fs.writeFileSync(file, JSON.stringify(results, null, 1));
  console.log(`written ${file}`);
})();
