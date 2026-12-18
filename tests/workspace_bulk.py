"""Keyboard bulk lifecycle checks. Use the workspace_accessibility.py Xvfb/AT-SPI setup."""

import argparse
import re
from pathlib import Path
from unittest.mock import patch

import workspace_capture as fixture
from workspace_accessibility import Atspi, focus, tab, tree

writes = []


def respond(handler):
    path = re.sub("^/v[0-9.]+", "", handler.path.split("?")[0])
    writes.append(path)
    if path == "/containers/" + "11" * 32 + "/stop":
        handler.send_error(404, "Gone")
        return
    handler.send_response(204)
    handler.end_headers()


def node(role, prefix):
    return next(
        item for item in tree()
        if item.get_role_name() == role and item.get_name().startswith(prefix)
    )


def actions():
    yield "960x700"
    yield "key:F9"
    yield from tab("Overview")
    yield "key:Return"
    yield from tab("More actions for Compose project analytics")
    yield "key:Return"
    yield from tab("Restart Compose project analytics")
    yield "key:Return"
    yield "focus-dialog"
    assert focus() == "Cancel"
    node("dialog", "Restart 1 container?")
    node("label", "analytics-redis-1\n" + "0e" * 32)
    node("label", "Restarting interrupts")
    yield "restart-review"
    yield "key:Escape"
    yield "focus-main"
    assert not writes
    yield "key:F9"
    yield from tab("Containers")
    yield "key:Return"
    yield from tab("Search containers or projects")
    for letter in "ana":
        yield "key:" + letter
    yield from tab("Select all visible")
    yield "key:space"
    node("label", "3 selected")
    yield "filtered"
    yield from tab("Search containers or projects")
    yield "key:Control_L+a"
    yield "key:BackSpace"
    # Clearing search collapses analytics, leaving only grafana checked.
    node("label", "1 selected")
    header = node("check box", "Select all visible")
    assert header.get_state_set().contains(Atspi.StateType.INDETERMINATE)
    yield "mixed"
    yield from tab("Select all visible")
    yield "key:space"
    node("label", "3 selected")
    yield "selected"
    yield from tab("Start (1)")
    yield "key:Return"
    yield "focus-dialog"
    assert focus() == "Cancel"
    node("label", "mailpit\n" + "10" * 32)
    yield "review"
    yield "drop:mailpit"
    node("label", "The inventory changed")
    start = next(
        item for item in tree()
        if item.get_role_name() == "button" and item.get_name() == "Start"
    )
    assert not start.get_state_set().contains(Atspi.StateType.SENSITIVE)
    yield "gone"
    yield "key:Escape"
    yield "focus-main"
    assert not writes
    yield from tab("Stop (2)")
    yield "key:Return"
    yield "focus-dialog"
    node("label", "grafana\n" + "0f" * 32 + "\n\nregistry\n" + "11" * 32)
    yield "stop"
    yield from tab("Stop")
    yield "key:Return"
    yield "focus-main"
    assert sorted(writes) == ["/containers/" + i * 32 + "/stop" for i in ["0f", "11"]]
    yield from tab("Details")
    yield "key:Return"
    details = node("label", "grafana · " + "0f" * 32).get_name()
    assert "succeeded" in details and "registry · " + "11" * 32 in details
    assert "failed" in details
    yield "details"


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("output", type=Path)
    with patch.object(fixture.Handler, "do_POST", respond, create=True):
        fixture.run(
            parser.parse_args().output,
            actions(),
            "target/debug/native-docker-desktop",
            True,
            atspi=True,
        )
