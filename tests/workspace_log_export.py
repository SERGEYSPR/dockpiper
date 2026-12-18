"""Run under the workspace_accessibility.py Xvfb/AT-SPI setup."""
import argparse
import os
import tempfile
from contextlib import chdir
from pathlib import Path
from unittest.mock import patch

import workspace_capture as fixture
from workspace_accessibility import focus, tab, tree

original_get = fixture.Handler.do_GET
destination = Path("logs.txt")


def logs(handler):
    if not handler.path.partition("?")[0].endswith("/logs"):
        return original_get(handler)
    handler.send_response(200)
    handler.end_headers()
    for i, message in enumerate(["skip", "YES A", "hidden", "yes B", "unmatched"]):
        buf = f"2026-12-14T11:00:0{i}.000000000Z {message}\n".encode()
        channel = 2 if i == 3 else 1
        handler.wfile.write(bytes([channel, 0, 0, 0]) + len(buf).to_bytes(4, "big") + buf)


def activate(target):
    yield from tab(target)
    yield "key:Return"


def review(source):
    yield from activate("Logs")
    yield from tab("Search logs")
    for letter in "yes":
        yield "key:" + letter
    yield source
    yield from activate("Export…")
    yield "focus-dialog"
    assert focus() == "Cancel"
    body = next(item.get_name() for item in tree() if item.get_name().startswith(source + " "))
    print(body, flush=True)
    assert "secrets" in body and " of " in body


def actions():
    yield "960x700"
    yield "key:F9"
    yield from activate("Containers")
    yield from activate("Open Compose project storefront")
    yield from review("Project")
    yield "key:Escape"
    yield "focus-main"
    assert not destination.exists()
    yield from activate("Services")
    yield from activate("Inspect api")
    yield from review("Container")
    yield from activate("Choose File…")
    yield "focus-dialog"
    yield "key:Escape"
    yield "focus-main"
    assert not destination.exists()
    yield from activate("Export…")
    yield "focus-dialog"
    yield from activate("Choose File…")
    yield "focus-dialog"
    yield "key:Return"
    yield "focus-dialog"
    assert any(x.get_name() == "Logs exported" for x in tree())
    assert destination.read_text() == (
        "2026-12-14T11:00:01.000000000Z │ stdout   │ YES A\n"
        "2026-12-14T11:00:03.000000000Z │ stderr   │ yes B\n"
    )


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("output", type=Path)
    os.environ["GDK_DEBUG"] = "no-portals"
    output = parser.parse_args().output.resolve()
    binary = Path("target/debug/native-docker-desktop").resolve()
    with tempfile.TemporaryDirectory() as work, chdir(work), patch.object(fixture.Handler, "do_GET", logs):
        fixture.run(
            output,
            actions(),
            str(binary),
            True,
            atspi=True,
        )
