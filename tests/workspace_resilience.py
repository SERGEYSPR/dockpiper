"""Exercise the GTK client through a read-only relay to a disposable rootless Engine."""

import argparse
from collections import Counter
from concurrent.futures import ThreadPoolExecutor
import os
from pathlib import Path
import re
import select
import socket
import socketserver
import subprocess
import tempfile
import threading
import time
from urllib.parse import parse_qs, urlsplit
import uuid

import workspace_accessibility as ui


def docker(*args):
    return subprocess.check_output(["docker", *args], text=True).strip()


def inventory():
    return [
        sorted(docker(*args.split()).splitlines())
        for args in (
            "ps -aq --no-trunc",
            "image ls -aq --no-trunc",
            "network ls -q --no-trunc",
            "volume ls -q",
        )
    ]


class Relay(socketserver.ThreadingMixIn, socketserver.UnixStreamServer):
    daemon_threads = True

    def __init__(self, path, upstream):
        super().__init__(path, Read)
        self.upstream = upstream
        self.counts = Counter()
        self.requests = self.counts.keys()
        self.writes = []
        self.offline = threading.Event()
        self.fail = None
        self.lock = threading.Lock()
        self.active = {}
        self.peak = Counter()


class Read(socketserver.BaseRequestHandler):
    def handle(self):
        try:
            self.forward()
        except (BrokenPipeError, ConnectionResetError):
            pass
        finally:
            with self.server.lock:
                self.server.active.pop(self, None)

    def forward(self):
        client, relay = self.request, self.server
        if relay.offline.is_set():
            return
        header = b""
        while b"\r\n\r\n" not in header:
            data = client.recv(4096)
            if not data:
                return
            header += data
        method, url, _ = header.split(b"\r\n", 1)[0].decode().split()
        path = re.sub(r"^/v[0-9.]+/", "/", url.split("?")[0])
        if method not in ("GET", "HEAD"):
            relay.writes.append(method)
            return
        with relay.lock:
            relay.counts[path] += 1
        if path == relay.fail:
            client.sendall(b"HTTP/1.1 500 Error\r\nConnection: close\r\n\r\n{}")
            return
        # Force one request per socket so each stream has a measurable lifetime.
        header = re.sub(rb"(?im)^connection:.*?\r\n", b"", header)
        with socket.socket(socket.AF_UNIX) as upstream:
            upstream.connect(relay.upstream)
            upstream.sendall(
                header.split(b"\r\n\r\n")[0] + b"\r\nConnection: close\r\n\r\n"
            )
            follow = parse_qs(urlsplit(url).query).get("follow") == ["true"]
            if (
                path == "/events"
                or path.endswith("/stats")
                or (path.endswith("/logs") and follow)
            ):
                with relay.lock:
                    relay.active[self] = path
                    counts = Counter(p.rsplit("/", 1)[1] for p in relay.active.values())
                    relay.peak |= counts
            while not relay.offline.is_set():
                ready = select.select([client, upstream], [], [], 0.05)[0]
                if client in ready:
                    return
                if upstream in ready:
                    data = upstream.recv(65536)
                    if not data:
                        return
                    client.sendall(data)


def wait(label, condition, timeout=12):
    start = time.monotonic()
    while time.monotonic() - start < timeout:
        result = condition()
        if result:
            print(label, round(time.monotonic() - start, 3), "s", flush=True)
            return result
        time.sleep(0.06)
    raise AssertionError(f"Timed out: {label}")


def find(role, name):
    return next(
        (
            n
            for n in ui.tree()
            if n.get_role_name() == role and n.get_name().startswith(name)
        ),
        None,
    )


def activate(name, role="button"):
    node = wait(name, lambda: find(role, name))
    assert node.do_action(0), (name, node.get_n_actions())


def exercise(relay, app, run, ids, create, size):
    def streams(*paths):
        expected = sorted(paths)
        wait(f"streams {expected}", lambda: sorted(relay.active.values()) == expected)

    def check_logs(index):
        name = f"{run}-{index}"
        activate("Inspect container " + name)
        activate("Logs", "page tab")
        path = "/containers/" + ids[index]
        wait("initial history", lambda: find("label", "●  End of history"))
        activate("Follow", "switch")
        streams("/events", path + "/stats", path + "/logs")

        def content():
            node = find("text", "Log output")
            return node and ui.Atspi.Text.get_text(node, 0, -1)

        logs = wait("log text", content)
        assert f"source{index}" in logs and f"source{1-index}" not in logs

    def memory():
        lines = Path(f"/proc/{app.pid}/status").read_text().splitlines()
        print([line for line in lines if line.startswith(("VmHWM:", "VmRSS:"))])

    yield "1280x780"
    streams("/events")
    memory()
    check_logs(0)
    yield "following"
    relay.offline.set()
    streams()
    wait(
        "disconnected",
        lambda: find("alert", "") and not find("label", "Engine connected"),
    )
    assert find("label", "●  Connection lost")
    assert (
        not find("switch", "Follow")
        .get_state_set()
        .contains(ui.Atspi.StateType.SENSITIVE)
    )
    yield "offline"
    activate("Stats", "page tab")
    wait("stale statistics", lambda: find("label", "Statistics stream ended"))
    time.sleep(0.35)  # Allow the GTK stack crossfade to finish.
    assert find("label", "Statistics stream ended")
    yield "offline-stats"
    renamed = run + "-renamed"
    docker("rename", ids[0], renamed)
    relay.offline.clear()
    wait("recovered", lambda: find("button", "Inspect container " + renamed))
    streams("/events")
    assert (
        find("button", "Stop container " + renamed)
        .get_state_set()
        .contains(ui.Atspi.StateType.SENSITIVE)
    )
    assert not find("button", "Inspect container " + run + "-0")
    docker("rename", ids[0], run + "-0")
    wait("external rename", lambda: find("button", "Inspect container " + run + "-0"))
    relay.fail = "/containers/json"
    activate("Refresh Docker inventory")
    wait("stale", lambda: find("alert", "Containers · stale data"))
    assert find("button", "Inspect container " + run + "-0")

    def can_stop():
        node = find("button", "Stop container " + run + "-0")
        return node and node.get_state_set().contains(ui.Atspi.StateType.SENSITIVE)

    assert not can_stop()
    yield "stale"
    relay.fail = None
    activate("Retry")
    wait("fresh", lambda: not find("alert", "Containers · stale data"))
    assert can_stop()
    yield "fresh"
    relay.fail = "/networks"
    activate("Refresh Docker inventory")
    wait("partial failure", lambda: find("alert", "Networks · stale data"))
    assert can_stop()
    yield "partial"
    relay.fail = None
    activate("Retry")
    wait("networks fresh", lambda: not find("alert", "Networks · stale data"))
    start = time.monotonic()
    count = relay.counts["/containers/json"]
    with ThreadPoolExecutor(8) as pool:
        list(pool.map(create, range(2, size + 2)))
    print("burst", size, time.monotonic() - start)
    wait("burst visible", lambda: find("label", f"0/{size} running"))
    reads = relay.counts["/containers/json"] - count
    print("container reads", reads)
    assert 0 < reads < size
    yield "burst"
    memory()
    for iteration in range(8):
        check_logs(iteration % 2)
        if iteration == 1:

            def discarded():
                return next(
                    (
                        n.get_name()
                        for n in ui.tree()
                        if "2000 records" in n.get_name()
                        and "oldest discarded" in n.get_name()
                    ),
                    None,
                )

            first = wait("eviction", discarded, 30)
            print(first)
            yield "bounded"
            time.sleep(3)
            last = wait("continued eviction", discarded)
            assert first != last
            print(last)
        activate("Containers")
        streams("/events")
        memory()
    activate("Close")
    assert app.wait(timeout=6) == 0
    streams()
    print("peak streams", relay.peak, "writes", relay.writes)
    assert not relay.writes


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("output", type=Path)
    parser.add_argument("--size", type=int, default=512)
    args = parser.parse_args()
    args.output.mkdir(parents=True, exist_ok=True)
    root = Path(os.environ["WR_ENGINE_DIR"])
    host = os.environ["DOCKER_HOST"]
    if args.size < 2:
        parser.error("--size must be at least 2")
    if (
        not re.fullmatch(r"/tmp/wr-eng\.[\w-]+", str(root))
        or host != f"unix://{root}/engine.sock"
        or os.environ.get("DOCKER_CONTEXT")
        or docker("info", "--format", "{{.DockerRootDir}}") != str(root / "data")
        or "rootless" not in docker("info", "--format", "{{.SecurityOptions}}")
    ):
        raise RuntimeError("Requires a disposable wr-eng rootless Engine")
    run = "wr034-" + uuid.uuid4().hex[:8]
    before = inventory()
    ids = {}

    def create(index):
        options = ["--name", f"{run}-{index}", "--label", f"wr034={run}"]
        if index >= 2:
            options += [
                "--label",
                f"com.docker.compose.project={run}",
                "--label",
                "com.docker.compose.service=bulk",
            ]
        marker = "source1\n" * 250 + "source1" if index == 1 else "source0"
        ids[index] = docker(
            "create", "--pull=never", *options, "wr-fixture:local", marker
        )

    try:
        for index in range(2):
            create(index)
            docker("start", ids[index])
        with tempfile.TemporaryDirectory() as folder:
            path = folder + "/s"
            env = dict(
                os.environ,
                HOME=folder,
                XDG_CONFIG_HOME=folder,
                DOCKER_CONFIG=folder,
                DOCKER_HOST="unix://" + path,
                GTK_A11Y="atspi",
                GDK_BACKEND="x11",
                GSK_RENDERER="cairo",
                GIO_USE_VFS="local",
                GSETTINGS_BACKEND="memory",
            )
            with Relay(path, str(root / "engine.sock")) as relay:
                threading.Thread(target=relay.serve_forever, daemon=True).start()
                with subprocess.Popen(
                    ["target/debug/native-docker-desktop"], env=env
                ) as app:
                    try:
                        actions = exercise(relay, app, run, ids, create, args.size)
                        ui.fixture.capture(app, args.output, actions, relay)
                    finally:
                        app.terminate()
                        app.wait()
                        wait("no observers on exit", lambda: not relay.active)
                        relay.shutdown()
    finally:
        if ids:
            docker("rm", "-f", *ids.values())
        assert inventory() == before
        print("unrelated inventory unchanged")


if __name__ == "__main__":
    main()
