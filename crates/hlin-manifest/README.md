# hlin-manifest

The contract between a platform and [Hlin](https://github.com/colliery-io/hlin):
the manifest a platform serves about itself.

Hlin is where people work across many platforms. Each platform ships its own UI
as modules, and the shell hosts each module in a sandboxed frame. The manifest
says where that UI is. It does not say what the data is: the shell draws no
platform data. This crate is that contract, and it depends on nothing else in
the project.

## What is in here

**The manifest.** What a platform declares: its navigation, its panels (each
one a module, `ui`), the parameters each module responds to (`time_range`,
`select`), where module code lives (`assets`), the routes modules may call
(`routes`), and lifecycle for anything on its way out. A panel without `ui` is
refused, with a message that names it.

**The `options.v1` envelope.** The choices of a `select` parameter, with its
limits. It is the one envelope left.

**Contract identity.** A fingerprint over the parts of a manifest that are a
promise, computed as SHA-256 over RFC 8785 canonical JSON, and a diff that
classifies one contract against another. Titles, descriptions and navigation
labels are excluded: the hash moves when a promise moves, not when a word
changes. The canonical form has a version, `CONTRACT_HASH_VERSION`; a shell
stores it with each hash and re-baselines, without judging, when it differs.

## Schema version 2

`SUPPORTED_SCHEMA_VERSION` is 2. What a platform must change from version 1:

- Give every panel a `ui` module, and declare `assets`. A panel without `ui` is
  refused.
- Remove `kind`, `envelope`, `data`, `refresh_ms`, `pushed` and `component`
  from each panel. A manifest that still sends them is read: the fields are
  ignored.
- Declare `time_range` on a panel or a page whose module follows the surface's
  time range. A navigation entry with `ui` may declare `params`, with
  `time_range` only.
- Set `schema_version` to 2.

## Features

`contract` is on by default and carries the manifest, the fingerprint and the
diff. A consumer that only reads `options.v1` can turn it off, and stops
compiling `sha2`, `semver` and `serde_jcs`:

```toml
hlin-manifest = { version = "0.2", default-features = false }
```

## Licence

MIT.
