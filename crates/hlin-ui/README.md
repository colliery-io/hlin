# hlin-ui

The browser half of [Hlin](https://github.com/colliery-io/hlin): the surface a
person composes, watches and shares.

Hlin is a composition shell over independently released platforms. The shell
draws no platform data (decision HLIN-A-0017): each panel and each page is the
platform's module, in its own sandboxed frame. The shell draws the chrome
around them and its own placeholders.

## The front end

One front end ships in Hlin's image: `crates/hlin-frontend`, a binary that
mounts this app (decision HLIN-A-0017). `App` takes no props. The picker, the
grid, the stream, the time controls, the light, dark and system switch, the
module frames and the placeholders all come from here.

```rust
use hlin_ui::app::App;
use leptos::prelude::*;

fn main() {
    console_error_panic_hook::set_once();
    leptos::mount::mount_to_body(|| view! { <App /> });
}
```

## Changing how it looks

Configuration only, with no rebuild. The shell's own stylesheet gives each
`--hlin-*` colour a default, light and dark. The shell serves a theme
stylesheet (`[brand] theme`) after it, and the operator's brand stylesheet
(`[brand] stylesheet`) after the theme. The image ships Aurora's theme at
`/usr/share/hlin/themes/aurora.css`.

```toml
[brand]
name = "Acme Operations"
theme = "/usr/share/hlin/themes/aurora.css"
stylesheet = "/etc/hlin-brand/brand.css"
```

## What this crate does not decide

Which panels exist, what they show, or what a click does. Panels come from
platforms, and each platform's module draws its own. A module asks the shell
for what only the shell can do, over the bridge.

## License

MIT
