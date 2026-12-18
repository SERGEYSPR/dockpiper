"""Capture GTK against an isolated, read-only synthetic Engine inside Xvfb."""

import argparse
import ctypes
import http.server
import json
import os
from pathlib import Path
import queue
import re
import socketserver
import subprocess
import tempfile
import threading
import time
from PIL import ImageGrab

names = "web-1 api-1 db-1 worker-1 redis-1 grafana mailpit registry".split()
images = "nginx:alpine storefront-api:dev postgres:16 analytics-worker:dev redis:7 grafana/grafana:10 axllent/mailpit:latest registry:2".split()
vnames = (
    "storefront_pgdata analytics_cache grafana_data registry_data old_pgdata".split()
)
vols = [
    dict(
        Name=v,
        Driver="local",
        Mountpoint="/var/lib/docker/volumes/" + v + "/_data",
        Scope="local",
        CreatedAt="2026-12-12T10:00:00Z",
        Labels={},
        Options={},
    )
    for v in vnames
]
imgs = []
containers = []
for i, n in enumerate(names):
    p = "storefront" if i < 3 else "analytics" if i < 5 else ""
    labels = (
        {"com.docker.compose.project": p, "com.docker.compose.service": n.split("-")[0]}
        if p
        else {}
    )
    img = "sha256:" + str(i + 1) * 64
    imgs.append(
        dict(
            Id=img,
            ParentId="",
            RepoTags=[images[i]],
            RepoDigests=[],
            Created=1797264000 - 3600 * (i + 1),
            Size=[18, 146, 416, 107, 117, 543, 32, 110][i] * 1000000,
            SharedSize=-1,
            Labels={},
            Containers=1,
        )
    )
    ports = [
        (8080, 80),
        (5000, 5000),
        (5432, 5432),
        None,
        None,
        (3000, 3000),
        (8025, 8025),
        (5001, 5000),
    ][i]
    state = i not in (3, 6)
    mounts = (
        [
            dict(
                Type="volume",
                Name=vnames[0],
                Source=vols[0]["Mountpoint"],
                Destination="/var/lib/postgresql/data",
                RW=True,
            )
        ]
        if i == 2
        else []
    )
    containers.append(
        dict(
            Id=("%02x" % (i + 10)) * 32,
            Names=["/" + (p + "-" if p else "") + n],
            Image=images[i],
            ImageID=img,
            Created=1780000000,
            State="running" if state else "exited",
            Status="Up 2 hours" if state else "Exited (0) 2 hours ago",
            Labels=labels,
            Ports=(
                [
                    dict(
                        IP="0.0.0.0",
                        PrivatePort=ports[1],
                        PublicPort=ports[0],
                        Type="tcp",
                    )
                ]
                if ports
                else []
            ),
            Mounts=mounts,
        )
    )


class Handler(http.server.BaseHTTPRequestHandler):
    def address_string(self):
        return "fixture"

    def do_GET(self):
        path = re.sub("^/v[0-9.]+", "", self.path.split("?")[0])
        self.server.requests.add(path)
        if path == "/containers/json":
            self.server.inventory_read.set()
            if self.server.fail_once:
                self.server.fail_once = False
                self.send_error(500, "Synthetic inventory outage")
                return
        r = {
            "/version": dict(ApiVersion="1.47", Version="27.5", Os="linux"),
            "/_ping": "OK",
            "/system/df": {
                "ImageUsage": {"TotalSize": sum(im["Size"] for im in imgs)},
                "VolumeUsage": {
                    "TotalCount": len(vols),
                    "Items": [
                        {"Name": v["Name"], "UsageData": {"Size": n * 1000000}}
                        for v, n in zip(vols, [1240, 512, 92, 418, 3500])
                    ],
                },
                "BuildCacheUsage": {
                    "TotalCount": 1,
                    "Items": [{"ID": "cache", "Shared": False, "Size": 2500000000}],
                },
            },
            "/containers/json": containers,
            "/images/json": imgs,
            "/volumes": dict(Volumes=vols, Warnings=[]),
            "/networks": self.server.networks,
            **{"/networks/" + net["Id"]: net for net in self.server.networks},
        }.get(path)
        if path == "/events":
            self.send_response(200)
            self.end_headers()
            while True:
                event = self.server.events.get()
                if event is None:
                    break
                self.wfile.write(json.dumps(event).encode() + b"\n")
                self.wfile.flush()
            return
        if path.startswith("/volumes/"):
            r = next(v for v in vols if v["Name"] == path.split("/")[-1])
        if (
            path.startswith("/containers/")
            and path.endswith("/json")
            and path != "/containers/json"
        ):
            c = next(x for x in containers if x["Id"] == path.split("/")[2])
            r = dict(
                Id=c["Id"],
                Name=c["Names"][0],
                Image=c["ImageID"],
                Config=dict(Image=c["Image"], Labels=c["Labels"], Env=["PORT=5000"]),
                State=dict(Running=c["State"] == "running", Status=c["State"]),
                Mounts=c["Mounts"],
                NetworkSettings=dict(Networks={}),
                Created="2026-12-12T10:00:00Z",
            )
        if (
            path != "/images/json"
            and path.startswith("/images/")
            and path.endswith("/json")
        ):
            r = next(im for im in imgs if im["Id"][-32:] in path) | dict(
                Architecture="amd64", Os="linux", Created="2026-12-12T10:00:00Z"
            )
        if path.endswith("/logs"):
            self.send_response(200)
            self.end_headers()
            for i, msg in enumerate(
                [
                    "Starting API server...",
                    "Connected to database",
                    "Listening on port 5000",
                    "GET /api/products 200 47ms",
                    "GET /api/orders 200 31ms",
                ]
            ):
                buf = f"2026-12-14T11:00:0{i}.000000000Z {msg}\n".encode()
                self.wfile.write(
                    bytes([1, 0, 0, 0]) + len(buf).to_bytes(4, "big") + buf
                )
            return
        if path.endswith("/stats"):
            self.send_response(200)
            self.end_headers()
            one_shot = "stream=false" in self.path
            if one_shot:
                assert "one-shot=true" in self.path
                self.server.samples[path] = self.server.samples.get(path, 0) + 1
            for i in [self.server.samples[path]] if one_shot else [1, 2]:
                self.wfile.write(
                    json.dumps(
                        dict(
                            read=f"2026-12-14T11:{i // 60:02}:{i % 60:02}.000000000Z",
                            cpu_stats=dict(
                                cpu_usage=dict(total_usage=18 * i),
                                system_cpu_usage=4000 * i,
                                online_cpus=4,
                            ),
                            memory_stats=dict(
                                usage=146 * 1024 * 1024, limit=1073741824
                            ),
                            networks=dict(
                                eth0=dict(rx_bytes=i * 650000, tx_bytes=i * 110000)
                            ),
                            blkio_stats=dict(
                                io_service_bytes_recursive=[
                                    dict(op="Read", value=i * 2000000),
                                    dict(op="Write", value=i * 50000),
                                ]
                            ),
                        )
                    ).encode()
                    + b"\n"
                )
                if one_shot:
                    return
                time.sleep(0.045)
            time.sleep(20)
            return
        self.send_response(200 if r is not None else 404)
        self.end_headers()
        self.wfile.write(r.encode() if type(r) == str else json.dumps(r).encode())


class Server(socketserver.ThreadingMixIn, socketserver.UnixStreamServer):
    daemon_threads = True

    networks = ()

    def invalidate(self, action):
        target = containers[-1]
        operation = "update"
        if action.startswith("drop:"):
            name = "/" + action.split(":", 1)[1]
            target = next(item for item in containers if name in item["Names"])
            containers.remove(target)
            operation = "destroy"
        self.fail_once = action == "event:fail"
        self.inventory_read.clear()
        self.events.put(
            dict(
                Type="container",
                Action=operation,
                Actor=dict(ID=target["Id"], Attributes={}),
                time=int(time.time()),
            )
        )
        if not self.inventory_read.wait(5):
            raise RuntimeError(f"No container inventory refresh after {action}")


def capture(app, output, actions, server):
    x = ctypes.CDLL("libX11.so.6")
    x.XOpenDisplay.restype = ctypes.c_void_p
    d = ctypes.c_void_p(x.XOpenDisplay(None))
    if not d:
        raise RuntimeError("Run under xvfb-run with a private X display")
    t = ctypes.CDLL("libXtst.so.6")
    required = {"/containers/json", "/images/json", "/volumes"}
    for _ in range(100):
        if app.poll() is not None:
            raise RuntimeError("GTK app exited during startup")
        tree = subprocess.check_output(["xwininfo", "-root", "-tree"], text=True)
        match = re.search(
            r'(0x[0-9a-f]+) "Native Docker Desktop".*? (\d+)x(\d+)\+', tree
        )
        if match and required <= server.requests:
            break
        time.sleep(0.1)
    else:
        raise RuntimeError(
            f"Window or fixture reads missing: {required-server.requests}"
        )
    win = int(match[1], 16)
    x.XSetInputFocus(d, win, 2, 0)
    width, height = map(int, match.groups()[1:])
    time.sleep(0.45)
    for action in actions:
        if app.poll() is not None:
            raise RuntimeError("GTK app exited during capture")
        if action.startswith("key:"):
            codes = []
            for key in action.split(":", 1)[1].split("+"):
                code = x.XKeysymToKeycode(d, x.XStringToKeysym(key.encode()))
                if not code:
                    raise ValueError(f"Unknown key: {action}")
                codes.append(code)
            for code in codes:
                t.XTestFakeKeyEvent(d, code, 1, 0)
            for code in reversed(codes):
                t.XTestFakeKeyEvent(d, code, 0, 0)
        elif action == "focus-dialog":
            # Bare Xvfb has no window manager to transfer keyboard focus.
            tree = subprocess.check_output(["xwininfo", "-root", "-tree"], text=True)
            dialog = re.search(r'(0x[0-9a-f]+).*?native-docker-desktop.*? (\d{3,})x(\d{3,})\+', tree)
            if not dialog or int(dialog[1], 16) == win:
                raise RuntimeError(f"No dialog: {tree}")
            x.XSetInputFocus(d, int(dialog[1], 16), 2, 0)
        elif action == "focus-main":
            x.XSetInputFocus(d, win, 2, 0)
        elif action in {"event:update", "event:fail"} or action.startswith("drop:"):
            server.invalidate(action)
        elif re.fullmatch(r"\d+,\d+", action):
            a, b = map(int, action.split(","))
            t.XTestFakeMotionEvent(d, -1, a, b, 0)
            t.XTestFakeButtonEvent(d, 1, 1, 0)
            t.XTestFakeButtonEvent(d, 1, 0, 0)
            t.XTestFakeMotionEvent(d, -1, 1640, 1040, 0)
        elif re.fullmatch(r"\d+x\d+", action):
            width, height = map(int, action.split("x"))
            x.XResizeWindow(d, win, width, height)
        elif re.fullmatch(r"[\w-]+", action):
            geometry = subprocess.check_output(["xwininfo", "-id", hex(win)], text=True)
            actual_width, actual_height = map(
                int, re.findall(r"(?:Width|Height): (\d+)", geometry)
            )
            print(
                f"{action}: requested {width}x{height}, actual {actual_width}x{actual_height}"
            )
            ImageGrab.grab(
                bbox=(0, 0, actual_width, actual_height), xdisplay=os.environ["DISPLAY"]
            ).save(output / (action + ".png"))
            continue
        else:
            raise ValueError(f"Invalid action: {action}")
        x.XFlush(d)
        time.sleep(0.04 if action == "key:Tab" else 0.4)
    x.XCloseDisplay(d)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "--long", action="store_true", help="Use a long Unix socket name"
    )
    parser.add_argument("--bin", default="target/debug/native-docker-desktop")
    parser.add_argument("output", type=Path)
    parser.add_argument(
        "actions",
        nargs="+",
        help="NAME saves NAME.png, X,Y clicks, WIDTHxHEIGHT resizes, key:Tab "
        "presses a keysym, event:update and event:fail trigger a refresh, "
        "drop:NAME removes a synthetic container and emits a destroy event",
    )
    args = parser.parse_args()
    run(args.output, args.actions, args.bin, args.long)


def run(output, actions, binary, long_path, *, atspi=False, networks=(), font=None):
    output.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(dir="/tmp", prefix="") as folder:
        sock = folder + (
            "/workspace-redesign-private-container-engine-for-local-development.sock"
            if long_path
            else "/s"
        )
        env = dict(
            os.environ,
            DOCKER_HOST="unix://" + sock,
            HOME=folder,
            XDG_CONFIG_HOME=folder,
            DOCKER_CONFIG=folder,
            GDK_BACKEND="x11",
            GSK_RENDERER="cairo",
            GTK_A11Y="atspi" if atspi else "none",
            GSETTINGS_BACKEND="memory",
            GIO_USE_VFS="local",
        )
        env.pop("DOCKER_CONTEXT", None)
        env.setdefault("ADW_DEBUG_COLOR_SCHEME", "prefer-light")
        if font:
            path = Path(folder, "gtk-4.0")
            path.mkdir()
            (path / "settings.ini").write_text(f"[Settings]\ngtk-font-name={font}\n")
        with Server(sock, Handler) as server:
            server.networks = networks
            server.requests = set()
            server.samples = {}
            server.events = queue.Queue()
            server.inventory_read = threading.Event()
            server.fail_once = False
            threading.Thread(
                target=server.serve_forever, args=(0.05,), daemon=True
            ).start()
            with subprocess.Popen([binary], env=env) as app:
                try:
                    capture(app, output, actions, server)
                finally:
                    app.terminate()
                    server.events.put(None)
                    server.shutdown()


if __name__ == "__main__":
    main()
