// Spike HLIN-T-0121: a stand-in for the shell's server. It serves the shell
// page, a module's files under /m/{platform}/ with the module CSP of
// HLIN-D-0007, and a stand-in request proxy under /p/{platform}/ that takes a
// key bound to one platform (the direct-call question).
const http = require('http');
const fs = require('fs');
const path = require('path');
const crypto = require('crypto');

const PORT = Number(process.env.PORT || 8799);
const ROOT = __dirname;
const DIST = path.join(ROOT, 'module', 'dist');
const TYPES = { '.html': 'text/html', '.js': 'text/javascript', '.wasm': 'application/wasm', '.css': 'text/css' };
const keys = new Map(); // key -> { platform, until }
const seen = []; // every request to /p/, for the tests

function file(res, full, headers) {
  fs.readFile(full, (error, bytes) => {
    if (error) { res.writeHead(404); res.end('not found'); return; }
    res.writeHead(200, { 'content-type': TYPES[path.extname(full)] || 'application/octet-stream', 'cache-control': 'no-store', ...headers });
    res.end(bytes);
  });
}

function moduleCsp(shell, platform, mode) {
  const own = `${shell}/m/${platform}/`;
  // 'bridge': HLIN-D-0007 as written. 'direct': also its own platform's
  // proxy. 'open': the whole shell, a test switch, to see what stops a call
  // once the CSP does not.
  const connect = mode === 'open' ? `${shell}/` : mode === 'direct' ? `${own} ${shell}/p/${platform}/` : own;
  return [
    "default-src 'none'",
    `script-src ${own} 'wasm-unsafe-eval'`,
    `style-src ${own} 'unsafe-inline'`,
    `img-src ${own} data: blob:`,
    `font-src ${own}`,
    `connect-src ${connect}`,
    "form-action 'none'",
    "base-uri 'none'",
    `frame-ancestors ${shell}`,
  ].join('; ');
}

const CORS = {
  'access-control-allow-origin': '*',
  'access-control-allow-headers': 'authorization, content-type, idempotency-key',
  'access-control-allow-methods': 'GET, POST',
  'access-control-max-age': '600',
};

http.createServer((req, res) => {
  const shell = `http://${req.headers.host}`;
  const url = new URL(req.url, shell);
  const parts = url.pathname.split('/').filter(Boolean);

  if (url.pathname === '/' || url.pathname === '/index.html') {
    return file(res, path.join(ROOT, 'shell', 'index.html'), {
      'content-security-policy': `frame-src ${shell}/m/`,
      'set-cookie': 'hlin_session=s3cret; Path=/; SameSite=Lax; HttpOnly',
    });
  }
  if (url.pathname === '/shell.js') return file(res, path.join(ROOT, 'shell', 'shell.js'), {});

  if (parts[0] === 'm' && parts.length >= 3) {
    const platform = parts[1];
    const rest = parts.slice(2).join('/');
    if (rest.includes('..')) { res.writeHead(404); return res.end(); }
    const base = parts[2] === 'probe' ? path.join(ROOT, 'probe', parts.slice(3).join('/')) : path.join(DIST, rest);
    // A module script is fetched from an opaque origin, so it needs CORS, as the shell's /m/ gives.
    return file(res, base, { 'access-control-allow-origin': '*', 'content-security-policy': moduleCsp(shell, platform, url.searchParams.get('csp') || 'bridge') });
  }

  // The page asks for a key for one of its frames. Same-origin only.
  if (parts[0] === 'key' && parts.length === 2) {
    if (req.headers['sec-fetch-site'] !== 'same-origin') { res.writeHead(403); return res.end('not from the shell'); }
    const key = crypto.randomBytes(24).toString('base64url');
    keys.set(key, { platform: parts[1], until: Date.now() + 60_000 });
    res.writeHead(200, { 'content-type': 'application/json' });
    return res.end(JSON.stringify({ key }));
  }

  if (parts[0] === 'p' && parts.length >= 2) {
    const platform = parts[1];
    const record = { method: req.method, path: url.pathname, origin: req.headers.origin || null, cookie: Boolean(req.headers.cookie), site: req.headers['sec-fetch-site'] || null };
    seen.push(record);
    if (req.method === 'OPTIONS') { res.writeHead(204, CORS); return res.end(); }
    const bearer = (req.headers.authorization || '').replace(/^Bearer /, '');
    const held = keys.get(bearer);
    let status = 200, refusal = null;
    if (!bearer) { status = 401; refusal = 'no_key'; }
    else if (!held || held.until < Date.now()) { status = 401; refusal = 'bad_key'; }
    else if (held.platform !== platform) { status = 403; refusal = 'wrong_platform'; }
    record.status = status;
    res.writeHead(status, { 'content-type': 'application/json', ...CORS });
    return res.end(JSON.stringify({ platform, refusal, cookie: record.cookie, origin: record.origin }));
  }

  if (url.pathname === '/seen') { res.writeHead(200, { 'content-type': 'application/json' }); return res.end(JSON.stringify(seen)); }
  res.writeHead(404); res.end('not found');
}).listen(PORT, '127.0.0.1', () => console.log(`spike shell on http://127.0.0.1:${PORT}`));
