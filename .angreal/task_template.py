"""The template of a simple panel (`templates/panel`), checked as a person uses it.

`angreal template check` renders the template with `angreal init`, once for
each example, and builds what it gets. It also renders the module of the
status widget again and compares it with the files in the repository: that
widget is made from the template, as the proof that the template stays true
(HLIN-T-0130). The continuous build runs it.
"""

import filecmp
import gzip
import os
import shutil
import subprocess
import tempfile

import angreal

# angreal loads each task file into one namespace, so these names carry a
# prefix that no other task file uses.
PANEL_ROOT = os.path.abspath(os.path.join(angreal.get_root(), ".."))
PANEL_TEMPLATE = os.path.join(PANEL_ROOT, "templates", "panel")
PANEL_EXAMPLES = ["number", "chart", "table"]

# The most lines that the module of an example may have (HLIN-T-0130).
PANEL_MOST_LINES = 40

# The values that give the module of the status widget.
PANEL_STATUS = {
    "name": "status",
    "title": "Service status",
    "example": "number",
    "address": "/api/status/uptime",
    "unit": "%",
    "every_seconds": 60,
    "port": 8090,
    "hlin_path": "",
}
PANEL_STATUS_MODULE = os.path.join(PANEL_ROOT, "crates", "widgets", "status", "module")
PANEL_STATUS_FILES = ["src/main.rs", "index.html", "boot.js", "module.css"]

panel_template = angreal.command_group(name="template", about="the template of a simple panel")


def _toml_value(value):
    if isinstance(value, int):
        return str(value)
    return '"' + str(value).replace("\\", "\\\\").replace('"', '\\"') + '"'


def _render(into, values):
    """Renders the template into `into`, as `angreal init` does for a person."""
    path = os.path.join(into, values["name"] + ".toml")
    with open(path, "w") as handle:
        for key, value in values.items():
            handle.write(f"{key} = {_toml_value(value)}\n")
    result = subprocess.run(
        ["angreal", "init", PANEL_TEMPLATE, "--values", path], cwd=into, capture_output=True, text=True
    )
    if result.returncode != 0:
        print(result.stdout, result.stderr)
        raise SystemExit(f"angreal init failed for {values['name']}")
    return os.path.join(into, values["name"])


def _run_step(command, cwd, env):
    print("+", " ".join(command))
    result = subprocess.run(command, cwd=cwd, env=env)
    if result.returncode != 0:
        raise SystemExit(result.returncode)


@panel_template()
@angreal.command(name="check", about="render the template, check it and build it")
@angreal.argument(
    name="release",
    long="release",
    takes_value=False,
    is_flag=True,
    help="also build the module of each example with `trunk build --release`, and give its size",
)
@angreal.argument(
    name="keep",
    long="keep",
    takes_value=False,
    is_flag=True,
    help="keep the rendered projects and their target folder",
)
def template_check(release=False, keep=False):
    work = tempfile.mkdtemp(prefix="hlin-template-")
    env = dict(os.environ)
    env["CARGO_TARGET_DIR"] = os.path.join(work, "target")
    failed = []
    try:
        # The status widget's module is the template's, file for file.
        status = _render(work, PANEL_STATUS)
        for name in PANEL_STATUS_FILES:
            rendered = os.path.join(status, "module", name)
            kept = os.path.join(PANEL_STATUS_MODULE, name)
            if not filecmp.cmp(rendered, kept, shallow=False):
                failed.append(f"crates/widgets/status/module/{name} is not what the template gives")

        for example in PANEL_EXAMPLES:
            values = dict(
                name=f"try-{example}",
                title=f"Try {example}",
                example=example,
                address="/api/data",
                unit="",
                every_seconds=30,
                port=8090,
                hlin_path=PANEL_ROOT,
            )
            project = _render(work, values)
            main = os.path.join(project, "module", "src", "main.rs")
            with open(main) as handle:
                lines = sum(1 for _ in handle)
            print(f"{example}: the module is {lines} lines")
            if lines >= PANEL_MOST_LINES:
                failed.append(f"the module of {example} is {lines} lines, not under {PANEL_MOST_LINES}")

            manifest = os.path.join(project, "Cargo.toml")
            _run_step(["cargo", "clippy", "--manifest-path", manifest, "-p", f"try-{example}-server",
                 "--", "-D", "warnings"], project, env)
            _run_step(["cargo", "clippy", "--manifest-path", manifest, "-p", f"try-{example}-module",
                 "--target", "wasm32-unknown-unknown", "--", "-D", "warnings"], project, env)
            if release:
                module = os.path.join(project, "module")
                _run_step(["trunk", "build", "--release"], module, env)
                dist = os.path.join(module, "dist")
                raw = packed = 0
                for name in os.listdir(dist):
                    with open(os.path.join(dist, name), "rb") as handle:
                        body = handle.read()
                    raw += len(body)
                    packed += len(gzip.compress(body, 9))
                print(f"{example}: the built module is {raw // 1024} KiB, {packed // 1024} KiB with gzip")
    finally:
        if keep:
            print(f"kept in {work}")
        else:
            shutil.rmtree(work, ignore_errors=True)

    for failure in failed:
        print("FAILED:", failure)
    if failed:
        raise SystemExit(1)
    print("The template renders, and each example builds.")
