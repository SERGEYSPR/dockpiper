"""Run under the workspace_accessibility.py Xvfb/AT-SPI setup."""
import argparse
import ctypes
import os
import select
import tempfile
from pathlib import Path
from unittest.mock import patch

import workspace_capture as fixture
from workspace_accessibility import Atspi, tab, tree

CONTENT = "services:\n  web:\n    image: ${IMAGE_NAME}\n    command: echo sample\n"


def activate(target):
    yield from tab(target)
    yield "key:Return"


def pick(path=None):
    yield from activate("Choose File…")
    yield "focus-dialog"
    if path:
        yield "key:Control_L+l"
        entry = next(i for i in tree() if i.get_state_set().contains(Atspi.StateType.FOCUSED))
        assert Atspi.EditableText.set_text_contents(entry, str(path))
        yield "key:Return"
        # GTK may select an existing Recent item before accepting it.
        if any(i.get_name() == "Choose a local Compose file" for i in tree()):
            yield "key:Return"
    else:
        yield "key:Escape"
    yield "focus-main"


def check(status, content=""):
    items = {x.get_name(): x for x in tree()}
    assert any(label.startswith(status) for label in items), items.keys()
    view = items["Read-only Compose file"]
    assert Atspi.Text.get_text(view, 0, -1) == content
    assert not view.get_state_set().contains(Atspi.StateType.EDITABLE)


def actions(path):
    yield "960x700"
    yield "key:F9"
    yield from activate("Containers")
    yield from activate("Open Compose project storefront")
    yield from activate("Compose file")
    yield "empty"
    check("No local file selected")
    yield from pick(path)
    yield "selected"
    check(f"Local file · {path}", CONTENT)
    yield from pick()
    check("Read-only · Complete snapshot", CONTENT)
    yield from activate("Logs")
    yield from activate("Compose file")
    check("No local file selected")
    path.write_text("a" * 262145)
    yield from pick(path)
    yield "large"
    check("File exceeds 256 KiB")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("output", type=Path)
    os.environ["GDK_DEBUG"] = "no-portals"
    output = parser.parse_args().output.resolve()
    with tempfile.TemporaryDirectory() as work:
        hint = Path(work, "untrusted.yml")
        hint.write_text("never open this file")
        path = Path(work, "compose.yaml")
        path.write_text(CONTENT)
        for container in fixture.containers[:3]:
            container["Labels"]["com.docker.compose.project.config_files"] = str(hint)
        # IN_OPEN catches even a discarded, undisplayed read of the label.
        libc = ctypes.CDLL(None)
        watch = libc.inotify_init()
        assert libc.inotify_add_watch(watch, bytes(hint), 0x20) >= 0
        try:
            with patch.object(fixture.Handler, "do_POST", create=True) as post, \
                 patch.object(fixture.Handler, "do_DELETE", create=True) as delete:
                fixture.run(output, actions(path), "target/debug/native-docker-desktop", True, atspi=True)
                post.assert_not_called()
                delete.assert_not_called()
            assert not select.select([watch], [], [], 0)[0], "Opened a path from project labels"
        finally:
            os.close(watch)
