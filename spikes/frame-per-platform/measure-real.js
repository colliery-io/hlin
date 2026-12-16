// Spike HLIN-T-0121: what one more frame of a real widget costs in the real
// shell. Needs `angreal demo up --with twenty --release`. Each case is a
// surface made through the shell's API, opened in a fresh browser.
// Usage: node measure-real.js [chromium]   (the argument: full Chromium)
const path = require('path');
const fs = require('fs');
const { execSync } = require('child_process');
const pw = require(path.join(__dirname, '..', '..', 'e2e', 'node_modules', 'playwright'));

const SHELL = 'http://127.0.0.1:8080';
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const median = (xs) => [...xs].sort((a, b) => a - b)[Math.floor(xs.length / 2)];
const WIDGETS = ['clock', 'counter', 'poll', 'notes', 'dice', 'stopwatch', 'quote', 'sparkline', 'kanban', 'status'];

function processes(marker) {
  const rows = execSync('ps -axo pid=,ppid=,rss=,command=', { maxBuffer: 1 << 26 }).toString().split('\n').map((line) => {
    const m = line.trim().match(/^(\d+)\s+(\d+)\s+(\d+)\s+(.*)$/);
    return m ? { pid: +m[1], ppid: +m[2], rss: +m[3], command: m[4] } : null;
  }).filter(Boolean);
  const marked = new Set(rows.filter((r) => r.command.includes(marker)).map((r) => r.pid));
  const root = rows.find((r) => marked.has(r.pid) && !marked.has(r.ppid) && !r.command.includes('--type='));
  const kids = new Set([root.pid]);
  for (let grew = true; grew;) { grew = false; for (const r of rows) if (kids.has(r.ppid) && !kids.has(r.pid)) { kids.add(r.pid); grew = true; } }
  const mine = rows.filter((r) => kids.has(r.pid));
  const renderers = mine.filter((r) => r.command.includes('--type=renderer'));
  const mb = (list) => Math.round((list.reduce((s, r) => s + r.rss, 0) / 1024) * 10) / 10;
  return { totalMb: mb(mine), rendererMb: mb(renderers), renderers: renderers.length };
}

async function api(method, route, body) {
  const answer = await fetch(`${SHELL}${route}`, { method, headers: { 'content-type': 'application/json', origin: SHELL }, body: body ? JSON.stringify(body) : undefined });
  if (!answer.ok) throw new Error(`${method} ${route}: ${answer.status} ${await answer.text()}`);
  return answer.status === 204 ? null : answer.json();
}

(async () => {
  const channel = process.argv[2];
  const cases = [
    ['empty surface', []],
    ...[1, 2, 5, 10].map((n) => [`counter x${n}`, Array(n).fill('counter')]),
    ...[1, 2, 5, 10].map((n) => [`kanban x${n}`, Array(n).fill('kanban')]),
    ['5 different widgets', WIDGETS.slice(0, 5)],
    ['10 different widgets', WIDGETS],
  ];
  const made = [];
  try {
    for (const entry of cases) {
      const [title, widgets] = entry;
      const layout = await api('POST', '/api/layouts', { title: `spike ${title}` });
      made.push(layout.id);
      await api('PUT', `/api/layouts/${layout.id}`, {
        title: `spike ${title}`, visibility: "personal",
        items: widgets.map((name, i) => ({ type: 'panel', platform_id: name, panel_key: name, selections: {}, position: { x: (i % 6) * 2, y: Math.floor(i / 6) * 4, w: 2, h: 4 } })),
      });
      entry.push(layout.id, []);
    }
    for (let run = 0; run < 5; run++) {
      for (const [title, widgets, id, runs] of [['blank page', [], null, (cases.blank ||= [])], ...cases]) {
        const marker = `--spike-marker=${Date.now()}${Math.random().toString(36).slice(2)}`;
        const browser = await pw.chromium.launch({ ...(channel ? { channel } : {}), args: [marker] });
        const page = await (await browser.newContext({ viewport: { width: 1280, height: 720 } })).newPage();
        await page.goto(id ? `${SHELL}/s/${id}` : 'about:blank');
        if (id) await page.locator('header.bar').first().waitFor({ state: 'visible' });
        if (widgets.length) {
          await page.waitForFunction((n) => document.querySelectorAll('section.panel[data-module="ready"]').length === n, widgets.length, { timeout: 30000 })
            .catch(async () => { throw new Error(`${title}: ${await page.evaluate(() => [...document.querySelectorAll('section.panel')].map((p) => p.dataset.module).join(','))}`); });
        }
        await sleep(3000);
        runs.push({ ...processes(marker), frames: page.frames().length - 1 });
        await browser.close();
      }
    }
  } finally {
    for (const id of made) await api('DELETE', `/api/layouts/${id}`).catch(() => {});
  }
  const rows = [['blank page', [], null, cases.blank], ...cases].map(([title, widgets, , runs]) => ({
    title, panels: widgets.length, frames: runs[0].frames, renderers: median(runs.map((r) => r.renderers)),
    rendererMb: median(runs.map((r) => r.rendererMb)), min: Math.min(...runs.map((r) => r.rendererMb)), max: Math.max(...runs.map((r) => r.rendererMb)),
    totalMb: median(runs.map((r) => r.totalMb)), runs,
  }));
  for (const r of rows) console.log(`  ${r.title.padEnd(22)} frames ${String(r.frames).padStart(2)} renderers ${r.renderers}  renderer ${r.rendererMb} MB (${r.min}–${r.max})  all processes ${r.totalMb} MB`);
  const file = path.join(__dirname, 'results', `real-${channel || 'headless-shell'}-${Date.now()}.json`);
  fs.writeFileSync(file, JSON.stringify(rows, null, 1));
  console.log(`written ${file}`);
})();
