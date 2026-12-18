"""Submit by keyboard, exercise conflict and retry against a private synthetic Engine."""

import argparse
import json
import time
from pathlib import Path
from unittest.mock import patch
from urllib.parse import urlparse, parse_qs

import workspace_capture as fixture
from workspace_run import activate, displayed, type_text

created = "d3" * 32
writes = []
start = f"/containers/{created}/start"


def post(handler):
    url = urlparse(handler.path)
    path = url.path[url.path.index("/containers/"):]
    writes.append(path)
    if path == "/containers/create":
        body = json.loads(handler.rfile.read(int(handler.headers["Content-Length"])))
        assert parse_qs(url.query)["name"] == ["preview"]
        assert body["Image"] == fixture.imgs[0]["Id"]
        assert body["ExposedPorts"] == {"80/tcp": {}}
        assert body["HostConfig"]["PortBindings"] == {
            "80/tcp": [{"HostIp": "127.0.0.1", "HostPort": "8081"}]
        }
        if len(writes) == 1:
            status, data = 409, {"message": "synthetic conflict"}
        else:
            time.sleep(1)
            container = dict(fixture.containers[0], Id=created, Names=["/preview"],
                             Labels={}, State="created", Status="Created")
            container["Ports"] = [dict(container["Ports"][0], PublicPort=8081)]
            fixture.containers.append(container)
            status, data = 201, {"Id": created, "Warnings": []}
    else:
        assert path == start
        if writes.count(start) == 1:
            status, data = 500, {"message": "private path"}
        else:
            fixture.containers[-1].update(State="running", Status="Up")
            status, data = 204, None
    handler.send_response(status)
    handler.end_headers()
    if data:
        handler.wfile.write(json.dumps(data).encode())


def actions():
    yield "1280x780"
    yield "key:F9"
    yield from activate("Images")
    yield from activate("More actions for sha256:1111")
    yield from activate("Run image")
    yield from type_text("preview")
    yield from activate("Add port")
    yield "key:Tab"
    yield from type_text("8081")
    yield "key:Tab"
    yield from type_text("80")
    yield from activate("Run container")
    yield "conflict"
    assert displayed("Could not create container")
    preview = "docker run -d --name preview -p 127.0.0.1:8081:80"
    assert displayed(preview)
    yield from activate("Run container")
    yield "key:Return"
    yield "pending"
    time.sleep(0.9)
    yield "start-failed"
    assert displayed("Created " + created)
    assert displayed(preview)
    assert not displayed("private path")
    yield from activate("Retry start")
    yield "success"
    assert displayed("Started container " + created[:12])
    assert displayed("Inspect container preview")
    assert displayed("Stop container preview")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("output", type=Path)
    parser.add_argument("--bin", default="target/debug/native-docker-desktop")
    args = parser.parse_args()
    with patch.object(fixture.Handler, "do_POST", post, create=True):
        fixture.run(args.output, actions(), args.bin, False, atspi=True)
    assert writes == ["/containers/create", "/containers/create", start, start], writes
