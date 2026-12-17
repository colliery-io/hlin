"""The walkthrough: the demo, asserted.

`angreal demo up` shows that Hlin runs. This shows that it degrades the way it
promises to, which is the harder and more interesting claim, and the one a
person watching a demo cannot check for themselves.

Every panel is drawn by a module (HLIN-A-0017), so the shell fetches no data
for any of them. What is asserted here is what the shell itself knows: which
platforms answer, what each offers, and the contract it caught a platform
breaking (HLIN-A-0002). What a module draws is for the browser tests.

Every step is an assertion with a sentence attached. The first one that fails
stops the run and exits non-zero, so a regression arrives named rather than as a
screenshot of something looking wrong.

Deliberately dependency-free: `urllib` and a line-by-line reader over the
server-sent event stream, so this runs wherever angreal does.
"""

import json
import os
import sys
import time
import urllib.error
import urllib.request

import angreal

from task_demo import PLATFORMS, SHELL, _alive, _registry, _remember, _start, _stop, demo

cwd = os.path.join(angreal.get_root(), "..")

#: The platform whose panels are killed and revived. The other one is the
#: control: its panels must go on working throughout, or "one platform
#: misbehaving" is indistinguishable from "the shell fell over".
SUBJECT = "stampmill"
CONTROL = "orebank"

#: The module panel the breaking manifest drops.
DROPPED = "module-only"

#: The control platform's module panel, which must stay offered throughout.
CONTROL_PANEL = "module-probe"


class Failed(Exception):
    """An assertion that did not hold, with what should have happened."""


def say(text=""):
    """Write progress where it will still be seen when this fails.

    angreal shows a task's stdout when the task succeeds and swallows it when
    it does not, which is exactly backwards for a script whose whole job is to
    name what went wrong. stderr comes through either way.
    """
    print(text, file=sys.stderr, flush=True)


def check(condition, said):
    if not condition:
        raise Failed(said)


def step(number, what):
    say(f"\n{number}. {what}")


# -- Talking to the shell -------------------------------------------------


def get(path, timeout=10):
    with urllib.request.urlopen(SHELL + path, timeout=timeout) as answer:
        return json.loads(answer.read().decode("utf-8"))


def send(method, path, body=None, timeout=10):
    data = json.dumps(body).encode("utf-8") if body is not None else b"{}"
    request = urllib.request.Request(
        SHELL + path, data=data, method=method, headers={"content-type": "application/json"}
    )
    try:
        with urllib.request.urlopen(request, timeout=timeout) as answer:
            raw = answer.read().decode("utf-8")
            return answer.status, json.loads(raw) if raw else None
    except urllib.error.HTTPError as error:
        raw = error.read().decode("utf-8", "replace")
        try:
            return error.code, json.loads(raw)
        except ValueError:
            return error.code, raw


def platform(name):
    """What `/api/platforms` says about one platform, or None."""
    return next((p for p in get("/api/platforms") if p["id"] == name), None)


def offers(name, key):
    """Whether the shell has `name` offering the panel `key`."""
    found = platform(name)
    return bool(found) and any(panel["key"] == key for panel in found["panels"])


def wait_until(condition, seconds=90):
    """Poll until `condition()` holds, or the time is up.

    Bounded and polled rather than slept through, because the shell's own
    timings (a ten second manifest poll, a two-observation debounce) mean the
    right answer can be half a minute away.
    """
    deadline = time.time() + seconds
    while time.time() < deadline:
        if condition():
            return True
        time.sleep(2)
    return False


def shell_log():
    entry = _registry().get("shell")
    if not entry:
        return ""
    try:
        with open(entry["log"]) as handle:
            return handle.read()
    except OSError:
        return ""


def wait_for_log(needle, seconds=90):
    deadline = time.time() + seconds
    while time.time() < deadline:
        if needle in shell_log():
            return True
        time.sleep(2)
    return False


# -- Managing the subject platform ----------------------------------------


def stop_subject():
    processes = _registry()
    entry = processes.get(SUBJECT)
    if entry:
        _stop(SUBJECT, entry)
        processes.pop(SUBJECT, None)
        _remember(processes)


def start_subject(breaking=False):
    port = next(p["port"] for p in PLATFORMS if p["name"] == SUBJECT)
    argv = [
        "./target/debug/hlin-sample-platform",
        "--name",
        SUBJECT,
        "--port",
        str(port),
        "--auth",
        "token",
        "--shell-keys",
        f"{SHELL}/.well-known/hlin-keys.json",
    ]
    if breaking:
        argv.append("--breaking")

    _start(SUBJECT, argv, port)

    deadline = time.time() + 30
    while time.time() < deadline:
        try:
            with urllib.request.urlopen(
                f"http://127.0.0.1:{port}/.well-known/hlin.json", timeout=2
            ) as answer:
                if answer.status == 200:
                    return True
        except Exception:
            pass
        time.sleep(0.5)
    return False


# -- The walkthrough ------------------------------------------------------


@demo()
@angreal.command(
    name="walkthrough",
    about="drive the running demo and assert what should happen",
    tool=angreal.ToolDescription(
        """
        Compose a surface of module panels from both platforms, then kill
        one, break its contract by dropping a module panel, and put it back,
        asserting what the shell knows at every step. Exits non-zero on the
        first assertion that fails.

        ## When to use
        - After `angreal demo up`
        - To check a change did not break how Hlin degrades

        Stops and restarts one sample platform, and leaves it running normally
        at the end. It touches nothing outside the demo.
        """,
        risk_level="safe",
    ),
)
def walkthrough():
    if not _registry().get("shell") or not _alive(_registry()["shell"]["pid"]):
        say("The demo is not running. Start it with `angreal demo up`.")
        return 1

    try:
        _walk()
    except Failed as failure:
        say(f"\nFAILED: {failure}")
        return 1
    except (urllib.error.URLError, OSError, TimeoutError) as error:
        say(f"\nFAILED: could not reach the shell: {error}")
        return 1
    finally:
        # However this went, leave the demo the way it was found.
        stop_subject()
        start_subject(breaking=False)

    say("\nEverything held.")
    return 0


def _walk():
    step(1, "both platforms are discovered, with their panels accepted")

    platforms = get("/api/platforms")
    by_id = {platform["id"]: platform for platform in platforms}

    for name in (CONTROL, SUBJECT):
        check(name in by_id, f"{name} should be listed by /api/platforms")
        check(
            by_id[name]["reachable"],
            f"{name} should be reachable; the shell is polling it every ten seconds",
        )
        check(
            by_id[name]["panels"],
            f"{name} should offer panels; an empty list means its manifest was rejected",
        )
        check(
            not by_id[name]["rejected"],
            f"{name} should have no rejected panels, and has {by_id[name]['rejected']}",
        )

    say(
        f"   {CONTROL}: {len(by_id[CONTROL]['panels'])} panels, "
        f"{SUBJECT}: {len(by_id[SUBJECT]['panels'])} panels"
    )

    step(2, "a surface is composed from module panels of both platforms")

    # A layout of its own, never the principal's home one, so running this
    # does not replace a surface somebody was just told to open.
    status, layout = send("POST", "/api/layouts", {"title": "Walkthrough"})
    check(status in (200, 201), f"creating a layout should succeed, and answered {status}")
    layout_id = layout["id"]

    check(
        offers(SUBJECT, DROPPED),
        f"{SUBJECT} should offer {DROPPED}, which the rest of this depends on",
    )
    check(offers(CONTROL, CONTROL_PANEL), f"{CONTROL} should offer {CONTROL_PANEL}")

    layout["title"] = "Walkthrough"
    layout["items"] = [
        {
            "type": "panel",
            "platform_id": CONTROL,
            "panel_key": CONTROL_PANEL,
            "position": {"x": 0, "y": 0, "w": 6, "h": 4},
        },
        {
            "type": "panel",
            "platform_id": SUBJECT,
            "panel_key": DROPPED,
            "position": {"x": 6, "y": 0, "w": 6, "h": 4},
        },
    ]

    status, written = send("PUT", f"/api/layouts/{layout_id}", layout)
    check(status == 200, f"writing the layout should succeed, and answered {status}")
    stored = [item for item in written["items"] if item["type"] == "panel"]
    check(len(stored) == 2, "both panels should have been stored")
    check(
        all(item["id"] for item in stored),
        "the shell should have given each panel an identity, since the browser sent none",
    )
    say(f"   layout {layout_id}: {CONTROL}/{CONTROL_PANEL} and {SUBJECT}/{DROPPED}")

    step(3, f"stopping {SUBJECT} makes it unreachable, and only it")

    stop_subject()

    check(
        wait_until(lambda: not (platform(SUBJECT) or {}).get("reachable", True), seconds=120),
        f"{SUBJECT} should be unreachable once it stops answering",
    )
    check(
        (platform(CONTROL) or {}).get("reachable"),
        f"{CONTROL} should still be reachable; one platform failing must not "
        "take the others with it",
    )
    say(f"   {SUBJECT} unreachable, {CONTROL} reachable")

    step(4, f"{SUBJECT} comes back having dropped {DROPPED} without a major bump")

    # The registry keeps the last violation, so one from an earlier run must
    # not count: only one recorded from here on does.
    since = time.strftime("%Y-%m-%dT%H:%M:%S", time.gmtime())
    check(start_subject(breaking=True), f"{SUBJECT} should restart with --breaking")

    check(
        wait_for_log("contract violation", seconds=120),
        "the shell log should carry a violation; the shell is the only thing "
        "enforcing this contract, so a silent shell means nobody is",
    )

    log = shell_log()
    violation = [line for line in log.splitlines() if "contract violation" in line]
    check(violation, "there should be a violation line to read")
    named = violation[-1]
    check(
        DROPPED in named,
        f"the violation should name the removed panel {DROPPED}, and says: {named}",
    )
    say(f"   {named.strip()[-160:]}")

    # And in a place an operator can still find it tomorrow. A log line is a
    # signal only for somebody who happens to be watching when it fires.
    # Waited for, because the log line can be written a moment before the
    # registry's view is.
    def fresh():
        found = (platform(SUBJECT) or {}).get("last_violation")
        return found if found and found.get("at", "")[:19] >= since else None

    wait_until(fresh, seconds=30)
    recorded = fresh()
    check(
        recorded,
        "the violation should be readable from /api/platforms, not only from the log",
    )
    if recorded:
        check(
            any(DROPPED in change for change in recorded.get("changes", [])),
            f"the recorded violation should name {DROPPED}: {recorded.get('changes')}",
        )
        say(f"   recorded: declared {recorded['declared']}, seen {recorded['seen']} time(s)")

    step(5, f"{DROPPED} is no longer offered, and the surface still holds it")

    check(
        wait_until(lambda: not offers(SUBJECT, DROPPED), seconds=60),
        f"{SUBJECT} should no longer offer {DROPPED}",
    )
    kept = get(f"/api/layouts/{layout_id}")
    check(
        any(
            item.get("panel_key") == DROPPED
            for item in kept["items"]
            if item["type"] == "panel"
        ),
        "the layout should keep the panel: a panel that was taken away says so on "
        "the surface, rather than vanishing with a person's work",
    )
    say(f"   {DROPPED} withdrawn; the layout still holds it")

    step(6, f"{SUBJECT} restarts normally and {DROPPED} comes back")

    stop_subject()
    check(start_subject(breaking=False), f"{SUBJECT} should restart")

    check(
        wait_until(lambda: offers(SUBJECT, DROPPED), seconds=180),
        f"{SUBJECT} should offer {DROPPED} again; a shell that noticed a panel "
        "leaving and not it returning would need restarting after every deploy",
    )
    say("   offered again, with no restart of the shell")
