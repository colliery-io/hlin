---
title: Hlin
description: One place to work across many systems, assembled by the people who use them.
---

One place to work across many systems, assembled by the people who use them.

Hlin is a workspace shell. Each platform declares, at runtime, what it offers,
and ships its own UI for it as modules. Hlin finds those declarations, runs
each module in a sandboxed frame, and lets a person put panels and pages from
any platform on a surface they made. The shell draws no platform data: each
panel is a module of its platform.

A person monitors and acts on many platforms in a day from one place, without
opening fifteen front ends.

## Quick Start

To put a panel of your platform on a surface, follow the
[Quick Start](tutorials/quickstart/). It makes a platform of one panel from the
template `templates/panel`.

To run the shell:

```bash
cargo install --path crates/hlin
hlin --help
```

## Crates

| Crate | Responsibility |
|---|---|
| `hlin` | The shell binary: discovery, registry, layouts, the request proxy, the store |
| `hlin-manifest` | The contract crate: manifest schema, panel modules, lifecycle, the `options.v1` envelope |
| `hlin-platform` | The server side of a platform, on axum: the manifest, the module files, the token check, idempotency and the event stream |

## Development

See the [Installation](how-to/installation/) guide.
