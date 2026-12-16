# Spike HLIN-T-0121: one clipped frame per platform, and direct calls

Throwaway code. It is not part of the workspace and is not meant to be merged.

- `module/`: a Leptos module that draws several panels, each in the area the
  page gives it (`trunk build --release`).
- `shell/`, `server.js`: a stand-in for the shell's page and server. The page
  hosts the same panels two ways: `mode=panel` (a sandboxed frame in each
  panel, as today) and `mode=platform` (one sandboxed frame per platform, the
  size of the grid, clipped to its panels). Frames get the sandbox and the
  module CSP of HLIN-D-0007.
- `probe/`: a plain module that calls the stand-in proxy itself with a key.
- `run.js`: drives it in Chromium (headless shell and full), Firefox and
  WebKit with the Playwright in `e2e/`, and writes `results/*.json`.

```sh
(cd module && trunk build --release)
npm --prefix ../../e2e ci
node run.js interaction      # clicks, typing, keyboard order, scroll, drag, resize
node run.js direct           # a module calling the proxy itself
node run.js memory memory-full
```
