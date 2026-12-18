# {{ title }}

A platform of one panel for [Hlin](https://github.com/colliery-io/hlin), made
from the template `templates/panel`.

- `server/`: the server. It serves the manifest, the module and
  `{{ address }}` under `/hlin`, on port {{ port }}.
- `module/`: the module. It fetches `{{ address }}` and draws the answer with
  Aurora. It fetches again on each change, on each new context and every
  {{ every_seconds }} seconds (`EVERY` in `module/src/main.rs`).

## Build and run

You need Rust, the target `wasm32-unknown-unknown` and
[Trunk](https://trunkrs.dev).

```sh
rustup target add wasm32-unknown-unknown
(cd module && trunk build --release)
cargo run -p {{ name }}-server
```

The server trusts the tokens of the shell at `HLIN_SHELL`
(default `http://127.0.0.1:8080`).

## Add the panel to a surface

1. Add the platform to the configuration of the shell, with the `base_url`
   that the server prints: `http://127.0.0.1:{{ port }}/hlin`.
2. Open a surface, select **Add panel** and select "{{ title }}".
