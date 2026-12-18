"""Frontend tasks.

One front end ships: `crates/hlin-frontend`, a binary that mounts `hlin-ui`
(HLIN-A-0017, point 7). Its look is configuration (`brand.theme`,
`brand.stylesheet`), served by the shell, so nobody rebuilds it to change one.

`trunk` drives the build, because a `wasm32` target and a server binary do not
share one crate cleanly.
"""

import os
import shutil
import subprocess

import angreal

cwd = os.path.join(angreal.get_root(), "..")

#: The one front end.
FRONTEND = os.path.join(cwd, "crates", "hlin-frontend")


def _require_trunk():
    if subprocess.run(["which", "trunk"], capture_output=True).returncode != 0:
        print(
            "trunk is not installed, and it is what builds the frontend.\n"
            "  cargo install trunk\n"
            "  rustup target add wasm32-unknown-unknown"
        )
        return False
    return True


ui = angreal.command_group(name="ui", about="commands for the frontend")


@ui()
@angreal.command(
    name="build",
    about="build the frontend the shell serves",
    tool=angreal.ToolDescription(
        """
        Compile the one front end (`crates/hlin-frontend`) to WebAssembly, into
        its `dist` directory, which is where the shell looks by default.

        ## When to use
        - Before running the shell, if you want something to look at
        - After changing anything in crates/hlin-ui

        A theme is not built: it is a stylesheet the shell serves
        (`brand.theme`).
        """,
        risk_level="safe",
    ),
)
def ui_build():
    if not _require_trunk():
        return 1
    return subprocess.run(["trunk", "build"], cwd=FRONTEND).returncode


@ui()
@angreal.command(name="watch", about="rebuild the frontend as it changes")
def ui_watch():
    if not _require_trunk():
        return 1
    return subprocess.run(["trunk", "watch"], cwd=FRONTEND).returncode


@ui()
@angreal.command(name="clean", about="remove the built frontend")
def ui_clean():
    dist = os.path.join(FRONTEND, "dist")
    if os.path.isdir(dist):
        shutil.rmtree(dist)
        print("removed the build of hlin-frontend")
    else:
        print("nothing to remove")
    return 0
