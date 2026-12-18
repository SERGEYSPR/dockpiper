"""Keyboard checks for Run using the workspace_accessibility.py Xvfb/AT-SPI setup."""

import argparse
from pathlib import Path
from unittest.mock import patch

import workspace_capture as fixture
from workspace_accessibility import focus, tab, tree


def activate(target):
    yield from tab(target)
    yield "key:Return"


def type_text(text):
    for char in text:
        yield "key:" + char


def displayed(text):
    return any(text in item.get_name() for item in tree())


def actions():
    yield "1280x780"
    yield "key:F9"
    yield from activate("Images")
    yield from activate("More actions for sha256:1111")
    yield from activate("Run image")
    assert focus() == "Container name"
    yield from type_text("preview")
    yield from activate("Add port")
    assert focus() == "Host IP"
    assert displayed("Host port must be")
    yield "key:Tab"
    yield from type_text("8081")
    yield "key:Tab"
    yield from type_text("80")
    preview = "docker run -d --name preview -p 127.0.0.1:8081:80"
    assert displayed(preview + " nginx:alpine")
    yield "valid"
    yield "1586x992"
    yield "wide"
    yield "960x700"
    yield "narrow"
    yield from activate("Mounts")
    yield from activate("Add mount")
    assert displayed("Mounts · row 1")
    yield from activate("Remove mount")
    yield from activate("Environment")
    yield from activate("Add variable")
    yield "key:q"
    yield "key:Tab"
    yield "key:w"
    yield from activate("Advanced")
    yield from activate("Network")
    yield from activate("Ports")
    assert displayed(preview + " -e q=<redacted> nginx:alpine")
    fixture.imgs.pop(0)
    yield from activate("Refresh Docker inventory")
    assert displayed("Choose an available local image")
    assert not displayed(preview)
    yield "missing"
    yield from activate("Cancel")
    assert focus().startswith("Inspect image")
    yield "cancel"


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("output", type=Path)
    parser.add_argument("--bin", default="target/debug/native-docker-desktop")
    args = parser.parse_args()
    writes = []

    def reject(handler):
        writes.append(handler.command)
        handler.send_error(405)

    with patch.multiple(fixture.Handler, create=True, do_POST=reject, do_DELETE=reject, do_PUT=reject):
        fixture.run(args.output, actions(), args.bin, False, atspi=True)
    assert not writes, writes
