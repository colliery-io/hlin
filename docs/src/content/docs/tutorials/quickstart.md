---
title: Quick Start
description: From an empty folder to a panel of your platform on a surface.
---

In Hlin, a platform shows its data in a panel. The shell draws no data: the
platform ships a small module, and the shell shows that module in a frame.
This tutorial makes a platform with one panel from a template, and puts the
panel on a surface.

The template gives two parts:

- **A server**, on the crate `hlin-platform`. It serves the manifest, the
  module and one address of data. It checks the token of the shell on each
  request.
- **A module**, on the SDK `hlin-module` and the kit Aurora. It fetches the
  address and draws the answer. The module is less than 40 lines.

## What you need

- Rust 1.93 or later, and the target for WebAssembly:
  `rustup target add wasm32-unknown-unknown`.
- [Trunk](https://trunkrs.dev): `cargo install trunk`.
- [angreal](https://github.com/angreal/angreal): `pip install angreal`.
- A clone of Hlin: `git clone https://github.com/colliery-io/hlin`.
- `curl`. The server uses it to get the keys of the shell.

## 1. Make the platform

In an empty folder, run one command:

```bash
angreal init /path/to/hlin/templates/panel
```

Answer the questions. Each question has a default:

| Question | Default | What it sets |
|---|---|---|
| `name` | `my-panel` | The folder, the id of the platform and the key of the panel |
| `title` | `My panel` | The title of the panel |
| `example` | `number` | What the panel draws: `number`, `chart` or `table` |
| `address` | `/api/data` | The address that the module fetches |
| `unit` | (none) | The unit of the number |
| `every_seconds` | `30` | The seconds between two fetches |
| `port` | `8100` | The port of the server |
| `hlin_path` | (none) | A clone of Hlin to build against. With no value, the build uses GitHub |

Until the crates of Hlin that the template uses are on crates.io, give
`hlin_path` the path of your clone.

To use the defaults with no questions, add `--defaults`.

The three examples:

| Example | The address gives | Aurora draws it with |
|---|---|---|
| `number` | One number, such as `42` | `StatTile` |
| `chart` | A list of numbers for the time range of the surface | `Sparkline` |
| `table` | A list of rows; the first row is the head | `Table` |

## 2. Build and start it

```bash
cd my-panel
(cd module && trunk build --release)
cargo run -p my-panel-server
```

The server prints the `base_url` of the platform:
`http://127.0.0.1:8100/hlin`.

The server trusts the tokens of the shell at `HLIN_SHELL`. The default is
`http://127.0.0.1:8080`.

## 3. Add the platform to the shell

Add the platform to the configuration of the shell:

```toml
[[platforms]]
id = "my-panel"
base_url = "http://127.0.0.1:8100/hlin"
auth = { strategy = "hlin-token" }
```

The `id` must be the `name` of the template. Start the shell again, or wait
for its next poll.

## 4. Put the panel on a surface

1. Open the shell and a surface.
2. Select **Edit**.
3. Find your platform in the list of panels, and select the title of your
   panel.
4. Select **Done**.

The panel shows the answer of the address, in the colours of the surface.

## When the panel fetches again

The shell does not poll data. The module fetches again:

- when the platform says `changed` on its event stream. In the server, call
  `platform.announce()` after a change;
- when the time range or a parameter of the surface changes;
- each `EVERY`, while the panel is visible. `EVERY` is in
  `module/src/main.rs`. Set it to the time that your data can be old.

## Change the data

The function `answer` in `server/src/main.rs` gives the data. Replace its body
with your own data. Keep the shape of the example: a number, a list of
numbers or a list of rows.

## The size of the module

A release build of a module of the template (`trunk build --release`, with
`wasm-opt`) is about 600 KiB, and about 200 KiB with gzip:

| Example | Size | With gzip |
|---|---|---|
| `number` | 622 KiB | 206 KiB |
| `chart` | 630 KiB | 211 KiB |
| `table` | 593 KiB | 198 KiB |

Most of it is Leptos and Aurora, not the code of the template. Measured on
2026-12-18 with Trunk 0.21 and `wasm-opt` version 123. To measure again, run
`angreal template check --release` in the clone of Hlin.
