"""Verify the bundled Tauri UI through Linux accessibility, without a test bridge."""
import json
import os
from pathlib import Path
import subprocess
import tempfile
import time

import gi

gi.require_version("Atspi", "2.0")
from gi.repository import Atspi


def descendants(node):
    yield node
    for i in range(node.get_child_count()):
        yield from descendants(node.get_child_at_index(i))


def wait_for(app, predicate):
    deadline = time.monotonic() + 30
    while time.monotonic() < deadline:
        if app.poll() is not None:
            raise RuntimeError(f"Desktop exited: {app.returncode}")
        for node in descendants(Atspi.get_desktop(0)):
            if predicate(node):
                return node
        time.sleep(0.1)
    raise TimeoutError(f"Missing desktop element: {predicate.__name__}")


def settings(node):
    return node.get_role() == Atspi.Role.PUSH_BUTTON and node.get_name() == "Настройки"


def version_value(node):
    return (node.get_role() == Atspi.Role.DESCRIPTION_VALUE
            and Atspi.Text.get_text(node, 0, -1) == version)


metadata = json.loads(subprocess.check_output(
    ["cargo", "metadata", "--locked", "--no-deps", "--format-version", "1"]))
version = next(p["version"] for p in metadata["packages"] if p["name"] == "desktop")
binary = Path(metadata["target_directory"]) / "debug" / "desktop"
with tempfile.TemporaryDirectory() as profile:
    env = dict(os.environ, XDG_DATA_HOME=profile, XDG_CONFIG_HOME=profile,
               XDG_CACHE_HOME=profile, GDK_BACKEND="x11", GTK_MODULES="gail:atk-bridge")
    with subprocess.Popen([binary], env=env) as process:
        try:
            button = wait_for(process, settings)
            if not button.do_action(0):
                raise RuntimeError("Cannot activate Settings")
            value = wait_for(process, version_value)
            print("Native Settings version:", Atspi.Text.get_text(value, 0, -1))
        finally:
            process.terminate()
