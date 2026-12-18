"""Keyboard-only GTK workspace acceptance tests with AT-SPI and synthetic data."""

import argparse
import time
from pathlib import Path
from PIL import Image

import gi
import workspace_capture as fixture

gi.require_version("Atspi", "2.0")
from gi.repository import Atspi, GLib


def walk(node):
    yield node
    for i in range(node.get_child_count()):
        if child := node.get_child_at_index(i):
            yield from walk(child)


def tree():
    context = GLib.MainContext.default()
    while context.pending():
        context.iteration(False)
    desktop = Atspi.get_desktop(0)
    app = next(
        item for item in walk(desktop) if item.get_name() == "native-docker-desktop"
    )
    return list(walk(app))


def focus():
    return next(
        (
            item.get_name()
            for item in tree()
            if item.get_state_set().contains(Atspi.StateType.FOCUSED)
        ),
        None,
    )


def tab(target):
    route = []
    for _ in range(50):
        current = focus()
        # "Inspect" must select the tab, not another "Inspect volume ..." row.
        if current == target or (target not in {"Inspect", "Local"} and (current or "").startswith(target)):
            print("Reached", current, flush=True)
            return
        route.append(current)
        yield "key:Tab"
    raise AssertionError(f"Unable to reach {target} via Tab: {route}")


def resized(size):
    return "1280x780" if size == "960x700" else "960x700"


def matrix(output, size):
    def save(name):
        yield name
        lines = []
        for item in tree():
            state = item.get_state_set()
            marker = "*" if state.contains(Atspi.StateType.FOCUSED) else " "
            lines.append(f"{marker}{item.get_role_name()} {item.get_name()}")
        (output / (name + ".txt")).write_text("\n".join(lines))
        print("Saved", name, focus(), flush=True)

    def activate(target):
        yield from tab(target)
        yield "key:Return"

    def page(target):
        yield "key:F9"
        yield from activate(target)
        yield from save(target.lower())

    yield size
    yield "key:F9"
    yield from save("rail")
    yield from activate("Containers")
    yield from save("containers")
    yield from activate("Open Compose project storefront")
    yield from save("project")
    for title in ["Logs", "Compose file", "Networks", "Volumes", "Services"]:
        yield from activate(title)
        if title == "Services":
            # Row CPU requires two independent one-shot samples.
            deadline = time.monotonic() + 7
            while not any(
                n.get_role_name() == "table row"
                and "Inspect api" in n.get_name()
                and "1.8% · 146 MiB" in n.get_name()
                for n in tree()
            ):
                if time.monotonic() >= deadline:
                    raise AssertionError("API service row did not match the stats fixture")
                time.sleep(0.1)
        yield from save("project-" + title.lower().replace(" ", "-"))
    yield from activate("Inspect api")
    yield from save("container")
    for title in ["Logs", "Stats", "Inspect", "Terminal", "Files"]:
        yield from activate(title)
        yield from save("container-" + title.lower())
    yield "key:Control_L+k"
    yield from save("palette")
    yield "key:z"
    yield "key:z"
    yield from save("empty")
    yield "key:Escape"
    yield from page("Images")
    yield from activate("Registry")
    yield from save("registry")
    yield from activate("Local")
    yield from activate("More actions for sha256:4444")
    yield from activate("Push image")
    yield from activate("Review push to")
    yield from save("push")
    yield from activate("Cancel")
    yield from activate("More actions for sha256:4444")
    yield from activate("Tag image")
    yield "focus-dialog"
    yield from save("tag")
    yield "key:Escape"
    yield "focus-main"
    yield from page("Images")
    yield from activate("Inspect image")
    yield from save("image")
    for title in ["Volumes", "Networks"]:
        yield from page(title)
        kind = title[:-1].lower()
        yield from activate("Create " + kind)
        yield "focus-dialog"
        yield "key:slash"
        yield from save("create-" + kind)
        yield "key:Escape"
        yield "focus-main"
        yield from activate("Inspect " + title[:-1].lower())
        yield from save(title[:-1].lower())
        if title == "Volumes":
            yield from activate("Files")
            yield from save("volume-files")
        yield from activate("Inspect")
        yield from save(title[:-1].lower() + "-inspect")
    yield from page("Builds")
    yield from page("Settings")
    yield from activate("Appearance")
    yield from save("appearance")
    yield from activate("Terminal")
    yield from save("shell")
    yield from page("Overview")
    yield from page("Containers")
    yield from activate("More actions for container 1010")
    yield from save("menu")
    yield resized(size)
    yield "event:update"
    yield from save("refreshed-menu")
    yield from activate("Remove container")
    yield "focus-dialog"
    yield from save("confirm")
    yield "key:Escape"
    yield "focus-main"
    yield "event:fail"
    yield from save("failure")
    yield from activate("Retry")
    yield from save("recovered")


def verify(output, size):
    expected = {
        "rail": ["*button Overview", "button Settings"],
        "overview": ["button Containers 8 (6 running)", "label Disk usage"],
        "containers": ["entry Search containers or projects", "table row Expand"],
        "project": ["page tab Services", "button Inspect api"],
        "project-services": ["*page tab Services", "button Inspect db"],
        "project-logs": ["*page tab Logs", "entry Search logs", "button Sources", "button Export…"],
        "project-compose-file": ["*page tab Compose file", "button Choose File…", "text Read-only Compose file"],
        "project-networks": ["*page tab Networks", "No network attachments"],
        "project-volumes": ["*page tab Volumes", "Preserved on project deletion"],
        "container": ["page tab Overview", "label Runtime"],
        "container-logs": ["*page tab Logs", "switch Follow", "text Log output", "button Export…"],
        "container-stats": [
            "*page tab Stats", "label CPU usage 1.8%", "label Memory usage 146 MiB",
            "label Network I/O RX 634.77 KiB/s", "label Network I/O TX 107.42 KiB/s",
            "label Block I/O Read 1.91 MiB/s", "label Block I/O Write 48.83 KiB/s",
        ],
        "container-inspect": ["*page tab Inspect", "entry Filter JSON", "text Container inspection JSON"],
        "container-terminal": ["*page tab Terminal", "button Open terminal", "text Interactive container terminal"],
        "container-files": ["*page tab Files", "text Container path", "button Open path"],
        "shell": ["*page tab Terminal", "label Container shell", "combo box /bin/sh"],
        "palette": ["*entry Name, service, tag or ID", "storefront-api-integration"],
        "empty": ["label No matching Engine resources"],
        "tag": ["dialog Tag local image", "text Repository", "text Tag", "button Add tag"],
        "push": ["label Source image ID  sha256:4444", "Destination  127.0.0.1:5000/test:preview", "*button Cancel", "button Push image"],
        "builds": ["entry Search builds", "button New build…", "No builds in this session"],
        "registry": ["page tab Registry", "text Registry port", "button Browse repositories"],
        "images": ["page tab Local", "entry Search images", "button Inspect image 127.0.0.1:5000/test:preview", "label aaa/integration-production-"],
        "image": ["button Copy ID", "label Repository tags"],
        "create-volume": ["dialog Create volume", "text Volume name", "Use 2–255 characters"],
        "volumes": ["button Create volume", "entry Search volumes", "button Inspect volume analytics_"],
        "volume": ["page tab Details", "button Copy mountpoint"],
        "volume-files": ["*page tab Files", "button Read volume"],
        "volume-inspect": ["*page tab Inspect", "label Driver options"],
        "create-network": ["dialog Create network", "text Network name", "text Subnet", "text IP range", "text Gateway", "Only ASCII letters"],
        "networks": ["button Create network", "entry Search networks", "button Inspect network integration-"],
        "network": ["page tab Details", "button Connect", "label Running", "label 172.24.0.2/16"],
        "network-inspect": ["*page tab Inspect", "label Network ID"],
        "settings": ["combo box Connection profile", "text Socket path", "switch Auto-connect on startup"],
        "appearance": ["*page tab Appearance", "radio button System", "radio button Dark"],
        "menu": ["menu item Inspect container", "*menu item Remove container 1010"],
        "refreshed-menu": ["*menu item Remove container 1010"],
        "confirm": ["dialog Remove container ‘mailpit’?", "*button Cancel"],
        "failure": ["alert Containers · stale data", "button Retry"],
        "recovered": ["button Start container mailpit"],
    }
    for name, checks in expected.items():
        text = (output / (name + ".txt")).read_text()
        for check in checks:
            if check not in text:
                raise AssertionError(f"{name}: missing {check!r}")
        if name == "recovered" and "stale data" in text:
            raise AssertionError("Retry did not clear the stale inventory alert")
        if name == "refreshed-menu":
            size = resized(size)
        with Image.open(output / (name + ".png")) as image:
            if image.size != tuple(map(int, size.split("x"))):
                raise AssertionError(f"{name}: requested {size}, got {image.size}")
    print(f"Verified {len(expected)} captures in {output}")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("output", type=Path)
    parser.add_argument("--size", default="960x700")
    args = parser.parse_args()
    long_name = "integration-" + "production-" * 8 + "canary"
    fixture.containers[1]["Names"] = ["/storefront-api-" + long_name]
    fixture.imgs[3]["RepoTags"] = ["aaa/" + long_name + ":latest", "127.0.0.1:5000/test:preview"]
    fixture.vols[1]["Name"] = "analytics_" + long_name
    network = dict(
        Name=long_name,
        Id="ab" * 32,
        Driver="bridge",
        Scope="local",
        Ingress=False,
        Containers={
            fixture.containers[1]["Id"]: dict(
                Name="storefront-api-1", IPv4Address="172.24.0.2/16"
            )
        },
    )
    fixture.run(
        args.output,
        matrix(args.output, args.size),
        "target/debug/native-docker-desktop",
        True,
        atspi=True,
        networks=[network],
        font="Adwaita Sans 14",
    )
    verify(args.output, args.size)
