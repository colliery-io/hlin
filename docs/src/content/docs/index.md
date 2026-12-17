---
title: Hlin
description: One place to work across many systems, assembled by the people who use them.
---

One place to work across many systems, assembled by the people who use them.

Hlin is a composition shell. Each platform declares, at runtime, what it can
show; Hlin discovers those declarations, renders every declared panel through a
single design system, and lets a person select panels from any platform and
arrange them into a surface they authored.

## Quick Start

```bash
cargo install --path crates/hlin
hlin --help
```

## Crates

| Crate | Responsibility |
|---|---|
| `hlin` | The shell binary: discovery, registry, aggregation, layouts, store |
| `hlin-manifest` | The contract crate: manifest schema, panel declarations, lifecycle, envelopes |
| `hlin-view` | The view registry: kinds, the kind/envelope acceptance matrix, rendering |
| `hlin-platform` | The server side of a platform, on axum: the manifest, the module files, the token check, idempotency and the event stream |

## Development

See the [Getting Started](how-to/installation/) guide.
