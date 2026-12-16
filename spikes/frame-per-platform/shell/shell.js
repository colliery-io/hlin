// Spike HLIN-T-0121: a stand-in for the shell's page. Two ways to host the
// same panels:
//   mode=panel     one sandboxed frame in each panel's body (today)
//   mode=platform  one sandboxed frame per platform, the size of the grid,
//                  clipped to the bodies of that platform's panels
const q = new URLSearchParams(location.search);
const MODE = q.get('mode') || 'platform';
const ORDER = (q.get('order') || 'ABA').split('').filter((c) => /[A-Z]/.test(c));
const COLS = Number(q.get('cols') || 4);
const ROWS = Number(q.get('rows') || 6);
const LIST = Number(q.get('list') || 4);
const CSP = q.get('csp') || 'bridge';
const MODULE = q.get('module') || 'index.html';
const HANDOFF = q.get('handoff') !== '0';
const ROWH = 40, GAP = 8, HEAD = 31;

const grid = document.getElementById('grid');
const shield = document.getElementById('shield');
const log = (window.__log = []);
const latency = (window.__latency = []);
const panels = [];
const holders = []; // one per frame: { el, platform, panel, ready, seq, sent, last }
const byWindow = new Map();

function note(entry) { log.push({ t: performance.now(), ...entry }); }

function makeFrame(platform, panel) {
  const el = document.createElement('iframe');
  el.setAttribute('sandbox', 'allow-scripts allow-forms');
  el.setAttribute('allow', '');
  el.setAttribute('referrerpolicy', 'no-referrer');
  el.title = panel ? `${panel} — ${platform}` : `Platform ${platform}`;
  if (MODE === 'platform' && HANDOFF) el.tabIndex = -1;
  el.src = `/m/${platform}/${MODULE}?csp=${CSP}`;
  const holder = { el, platform, panel, ready: false, seq: 0, sent: new Map(), last: null };
  holders.push(holder);
  return holder;
}

function build() {
  const perRow = Math.floor(12 / COLS);
  const counts = {};
  ORDER.forEach((platform, i) => {
    counts[platform] = (counts[platform] || 0) + 1;
    const id = `${platform}${counts[platform]}`;
    const el = document.createElement('section');
    el.className = 'panel';
    el.dataset.id = id;
    el.innerHTML = `
      <div class="head"><span class="handle">⠿</span><span class="title">${id}</span>
        <button class="chrome-btn">⋯</button></div>
      <span class="sentinel sentinel-in" tabindex="0"></span>
      <div class="body"></div>
      <span class="sentinel sentinel-back" tabindex="0"></span>
      <div class="resize"></div>`;
    const panel = { id, platform, title: `Panel ${id}`, x: (i % perRow) * COLS, y: Math.floor(i / perRow) * ROWS, w: COLS, h: ROWS, el, holder: null };
    panels.push(panel);
    grid.appendChild(el);
    el.querySelector('.chrome-btn').addEventListener('click', () => note({ type: 'shell-click', target: 'chrome', panel: id }));
    el.querySelector('.chrome-btn').addEventListener('focus', () => note({ type: 'shell-focus', target: 'chrome', panel: id }));
    drag(panel, el.querySelector('.handle'), 'move');
    drag(panel, el.querySelector('.resize'), 'resize');
    if (MODE === 'platform' && HANDOFF) {
      el.querySelector('.sentinel-in').addEventListener('focus', () => enter(panel, 'first'));
      el.querySelector('.sentinel-back').addEventListener('focus', () => enter(panel, 'last'));
    } else {
      el.querySelectorAll('.sentinel').forEach((s) => s.remove());
    }
    if (MODE === 'panel') {
      panel.holder = makeFrame(platform, id);
      el.querySelector('.body').appendChild(panel.holder.el);
    }
  });
  if (MODE === 'platform') {
    for (const platform of new Set(ORDER)) {
      const holder = makeFrame(platform, null);
      holder.el.className = 'platform';
      grid.appendChild(holder.el);
      panels.filter((p) => p.platform === platform).forEach((p) => (p.holder = holder));
    }
  }
  for (const holder of holders) byWindow.set(holder.el.contentWindow, holder);
}

function px(panel) {
  const colw = grid.clientWidth / 12;
  const box = { left: panel.x * colw + GAP / 2, top: panel.y * ROWH + GAP / 2, width: panel.w * colw - GAP, height: panel.h * ROWH - GAP };
  if (panel.moving) Object.assign(box, panel.moving);
  return box;
}

function send(holder, areas) {
  holder.last = areas;
  if (!holder.ready) return;
  holder.seq += 1;
  holder.sent.set(holder.seq, performance.now());
  holder.el.contentWindow.postMessage(JSON.stringify({ type: 'layout', seq: holder.seq, panels: areas }), '*');
}

function layout() {
  let bottom = 0;
  const areas = new Map();
  for (const panel of panels) {
    const box = px(panel);
    Object.assign(panel.el.style, { left: `${box.left}px`, top: `${box.top}px`, width: `${box.width}px`, height: `${box.height}px` });
    bottom = Math.max(bottom, box.top + box.height);
    // The body, inside the border and under the head.
    const body = { x: box.left + 1, y: box.top + 1 + HEAD, w: box.width - 2, h: box.height - HEAD - 2 };
    const area = { id: panel.id, title: panel.title, rows: LIST, ...(MODE === 'panel' ? { x: 0, y: 0, w: body.w, h: body.h } : body) };
    if (!areas.has(panel.holder)) areas.set(panel.holder, []);
    areas.get(panel.holder).push({ area, body });
  }
  grid.style.height = `${bottom + GAP}px`;
  for (const [holder, list] of areas) {
    if (MODE === 'platform') {
      holder.el.style.width = `${grid.clientWidth}px`;
      holder.el.style.height = `${bottom + GAP}px`;
      // Everything outside these rectangles is not drawn and takes no input.
      const path = list.map(({ body }) => `M${body.x} ${body.y} h${body.w} v${body.h} h${-body.w} Z`).join(' ');
      holder.el.style.clipPath = `path("${path}")`;
    }
    send(holder, list.map(({ area }) => area));
  }
}

// Keep the panels in the document in the order of the grid, so the keyboard
// meets them in that order.
function reorder() {
  const sorted = [...panels].sort((a, b) => a.y - b.y || a.x - b.x);
  // A frame that moves in the document loads again, so with a frame in each
  // panel the panels stay where they are.
  if (MODE === 'panel') return sorted;
  for (const panel of sorted) grid.insertBefore(panel.el, holders.find((h) => h.el.parentNode === grid)?.el || null);
  return sorted;
}

function enter(panel, end) {
  note({ type: 'shell-enter', panel: panel.id, end });
  panel.holder.el.focus();
  panel.holder.el.contentWindow.postMessage(JSON.stringify({ type: 'focus', panel: panel.id, end }), '*');
}

function leave(id, forward) {
  const sorted = reorder();
  const index = sorted.findIndex((p) => p.id === id);
  if (!forward) return sorted[index].el.querySelector('.chrome-btn').focus();
  const next = sorted[index + 1];
  if (next) next.el.querySelector('.chrome-btn').focus();
  else document.getElementById('menu-btn').focus();
}

function drag(panel, grip, kind) {
  grip.addEventListener('pointerdown', (down) => {
    down.preventDefault();
    grip.setPointerCapture(down.pointerId);
    shield.style.display = 'block';
    const start = px(panel);
    let frame = 0;
    const move = (event) => {
      const dx = event.clientX - down.clientX, dy = event.clientY - down.clientY;
      panel.moving = kind === 'move'
        ? { left: start.left + dx, top: start.top + dy }
        : { width: Math.max(120, start.width + dx), height: Math.max(80, start.height + dy) };
      if (!frame) frame = requestAnimationFrame(() => { frame = 0; layout(); });
    };
    const up = () => {
      grip.removeEventListener('pointermove', move);
      grip.removeEventListener('pointerup', up);
      const colw = grid.clientWidth / 12;
      const box = px(panel);
      if (kind === 'move') {
        panel.x = Math.max(0, Math.min(12 - panel.w, Math.round(box.left / colw)));
        panel.y = Math.max(0, Math.round(box.top / ROWH));
      } else {
        panel.w = Math.max(2, Math.round((box.width + GAP) / colw));
        panel.h = Math.max(2, Math.round((box.height + GAP) / ROWH));
      }
      delete panel.moving;
      shield.style.display = 'none';
      reorder();
      layout();
      note({ type: 'shell-drop', panel: panel.id, kind, x: panel.x, y: panel.y, w: panel.w, h: panel.h });
    };
    grip.addEventListener('pointermove', move);
    grip.addEventListener('pointerup', up);
  });
}

window.addEventListener('message', (event) => {
  const holder = byWindow.get(event.source);
  if (!holder) return;
  let data;
  try { data = JSON.parse(event.data); } catch { return; }
  if (data.type === 'ready') {
    holder.ready = true;
    if (holder.last) send(holder, holder.last);
  }
  if (data.type === 'laid') holder.laid = data.seq;
  if (data.type === 'drawn') {
    const at = holder.sent.get(data.seq);
    if (at !== undefined) latency.push(performance.now() - at);
    holder.sent.delete(data.seq);
  }
  if (data.type === 'leave' && MODE === 'platform' && HANDOFF) leave(data.panel, data.forward);
  note({ from: holder.platform, frame: holder.panel || 'platform', ...data });
});

// What the tests ask of the page.
window.__spike = {
  panels: () => panels.map((p) => ({ id: p.id, platform: p.platform, ...px(p) })),
  ready: () => holders.length > 0 && holders.every((h) => h.ready && (MODULE !== 'index.html' || h.laid >= 1)),
  frames: () => holders.length,
  call: (platform, ask) => {
    const holder = holders.find((h) => h.platform === platform);
    holder.el.contentWindow.postMessage(JSON.stringify({ type: 'call', ...ask }), '*');
  },
};

grid.addEventListener('click', (event) => { if (event.target === grid) note({ type: 'shell-click', target: 'grid' }); });
document.getElementById('menu-btn').addEventListener('click', () => { document.getElementById('menu').hidden = false; });
document.getElementById('menu-btn').addEventListener('focus', () => note({ type: 'shell-focus', target: 'menu-btn' }));
document.getElementById('menu-item').addEventListener('click', () => note({ type: 'shell-click', target: 'menu-item' }));
window.addEventListener('resize', layout);

build();
layout();
