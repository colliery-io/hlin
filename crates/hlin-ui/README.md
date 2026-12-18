# hlin-ui

The browser half of [Hlin](https://github.com/colliery-io/hlin): the surface a
person composes, watches and shares.

Hlin is a composition shell over independently released platforms. The shell
draws no platform data (decision HLIN-A-0017): each panel and each page is the
platform's module, in its own sandboxed frame. The shell draws the chrome
around them and its own placeholders.

## Making a front end

A front end is a binary that mounts this app. The picker, the grid, the
stream, the time controls, the module frames and the placeholders all come
from here.

```rust
use hlin_ui::app::App;
use leptos::prelude::*;

fn main() {
    console_error_panic_hook::set_once();
    leptos::mount::mount_to_body(|| view! { <App /> });
}
```

The look is a stylesheet. The shell's own gives each `--hlin-*` colour a
default, light and dark. Give `theme` (CSS text) to set them; the operator's
brand stylesheet comes after it.

Build it with [Trunk](https://trunkrs.dev), which produces a `dist` directory.

## Serving it

The shell serves whichever directory its `frontend` setting points at, so a
front end is a deployment artefact rather than a fork. On Kubernetes, put `dist`
in an image and name it:

```dockerfile
FROM busybox
COPY dist /dist
```

```sh
helm install hlin oci://ghcr.io/colliery-io/charts/hlin \
  --set config.frontendImage=ghcr.io/you/your-pack:1.0
```

An init container copies it over the front end the shell image shipped with. The
shell image stays upstream's, so a fix to the shell is a tag bump rather than
your rebuild.

## What this crate does not decide

Which panels exist, what they show, or what a click does. Panels come from
platforms, and each platform's module draws its own. A module asks the shell
for what only the shell can do, over the bridge.

## License

MIT
