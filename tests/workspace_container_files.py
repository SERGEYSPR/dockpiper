"""Read-only archive acceptance under the workspace_accessibility.py Xvfb setup."""
import argparse
import io
import tarfile
import threading
import time
from pathlib import Path
from unittest.mock import patch
from urllib.parse import parse_qs, urlsplit

import workspace_capture as fixture
from workspace_accessibility import Atspi, tab, tree

started = threading.Event()
release = threading.Event()
finished = threading.Event()
reads = []
original = fixture.Handler.do_GET


def get(self):
    request = urlsplit(self.path)
    if not request.path.endswith("/archive"):
        return original(self)
    name = parse_qs(request.query)["path"][0]
    reads.append((request.path.split("/")[-2], name))
    if name == "/denied":
        self.send_response(403)
        self.end_headers()
        self.wfile.write(b'{"message":"private raw failure"}')
        return
    delayed = name == "/slow"
    text = b"obsolete" if delayed else b"current"
    buf = io.BytesIO()
    with tarfile.open(fileobj=buf, mode="w") as archive:
        entry = tarfile.TarInfo(name[1:])
        entry.size = len(text)
        archive.addfile(entry, io.BytesIO(text))
    self.send_response(200)
    self.end_headers()
    if delayed:
        started.set()
        release.wait(12)
    try:
        self.wfile.write(buf.getvalue())
    except (BrokenPipeError, ConnectionResetError):
        assert delayed
    finally:
        if delayed:
            finished.set()


def activate(target):
    yield from tab(target)
    yield "key:Return"


def read(path):
    yield from tab("Container path")
    entry = next(i for i in tree() if i.get_name() == "Container path")
    assert Atspi.EditableText.set_text_contents(entry, path)
    yield "key:Return"


def actions():
    yield "960x700"
    yield "key:F9"
    yield from activate("Containers")
    yield from activate("Open Compose project storefront")
    yield from activate("Inspect api")
    yield from activate("Files")
    assert not reads
    yield from read("/denied")
    yield "denied"
    labels = [i.get_name() for i in tree()]
    assert "Access denied by Docker." in labels, labels
    assert "private raw failure" not in str(labels)
    yield from read("/slow")
    assert started.wait(2)
    yield "pending"
    yield "key:Alt_L+Left"
    yield from activate("Inspect db")
    yield from activate("Files")
    yield from read("/new")
    release.set()
    assert finished.wait(2)
    time.sleep(0.3)
    yield "second"
    view = next(i for i in tree() if i.get_name() == "Read-only container file")
    assert Atspi.Text.get_text(view, 0, -1) == "current"
    assert not view.get_state_set().contains(Atspi.StateType.EDITABLE)
    api, db = (c["Id"] for c in fixture.containers[1:3])
    assert reads == [(api, "/denied"), (api, "/slow"), (db, "/new")], reads


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("output", type=Path)
    with patch.object(fixture.Handler, "do_GET", get), \
         patch.object(fixture.Handler, "do_PUT", create=True) as put, \
         patch.object(fixture.Handler, "do_POST", create=True) as post, \
         patch.object(fixture.Handler, "do_DELETE", create=True) as delete:
        fixture.run(parser.parse_args().output, actions(), "target/debug/native-docker-desktop", True, atspi=True)
        for method in (put, post, delete):
            method.assert_not_called()
