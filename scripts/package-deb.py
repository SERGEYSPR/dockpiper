#!/usr/bin/env python3
"""Build a native Dockpiper Debian package without installing it."""

import gzip
import json
import os
import shutil
import subprocess
import tempfile
from email.utils import formatdate
from pathlib import Path


ROOT = Path(__file__).resolve().parents[1]
DIST = ROOT / "dist"
APP_ID = "io.github.dockpiper"
NOTICE_PREFIXES = ("LICENSE", "LICENCE", "COPYRIGHT", "NOTICE")


def output(*args):
    return subprocess.check_output(args, cwd=ROOT, text=True).strip()


def build():
    host = output("rustc", "--print", "host-tuple")
    if os.environ.get("CARGO_BUILD_TARGET", host) != host:
        raise SystemExit("Native builds only. Unset CARGO_BUILD_TARGET.")

    # Use Cargo's actual output path, including any custom target directory.
    messages = output("scripts/build.sh", "--message-format=json-render-diagnostics")
    for line in messages.splitlines():
        event = json.loads(line)
        if event.get("executable") and event["target"]["name"] == "dockpiper":
            return event["executable"], host
    raise SystemExit("Cargo did not produce the Dockpiper executable.")


def write_notices(doc, packages):
    (doc / "copyright").write_text(
        "Dockpiper and its icons are licensed under MIT OR Apache-2.0.\n"
        "See /usr/share/common-licenses/Apache-2.0 for the Apache license.\n"
        "See crates.txt.gz and rust-library.html.gz for dependency notices.\n"
        "The embedded volume reader uses the system C library.\n"
        "See /usr/share/doc/libc6/copyright for its notices.\n"
    )
    with gzip.open(doc / "crates.txt.gz", "wt", encoding="utf-8") as notices:
        for package in packages:
            if package["source"] is None:
                continue
            print(package["name"], package["version"], package["license"], file=notices)
            for path in sorted(Path(package["manifest_path"]).parent.iterdir()):
                if path.name.upper().startswith(NOTICE_PREFIXES) and path.is_file():
                    print(path.name, path.read_text(encoding="utf-8"), sep="\n", file=notices)
    rust = Path(output("rustc", "--print", "sysroot")) / "share/doc/rust"
    with gzip.open(doc / "rust-library.html.gz", "wb") as notices:
        notices.write((rust / "COPYRIGHT-library.html").read_bytes())


def package(work, binary, host):
    metadata = output(
        "cargo", "metadata", "--locked", "--format-version=1", "--filter-platform", host
    )
    packages = json.loads(metadata)["packages"]
    app = next(p for p in packages if Path(p["manifest_path"]) == ROOT / "Cargo.toml")
    # Debian sorts a tilde before the corresponding final release.
    version = app["version"].replace("-", "~", 1)
    debian = work / "debian"
    debian.mkdir()
    shutil.copyfile(ROOT / "packaging/deb/control", debian / "control")
    (debian / "changelog").write_text(
        f"dockpiper ({version}) unstable; urgency=medium\n\n"
        "  * Local release build.\n\n"
        f" -- Dockpiper local build <local@dockpiper.invalid>  {formatdate()}\n"
    )

    stage = work / "dockpiper"
    share = stage / "usr/share"
    doc = share / "doc/dockpiper"
    (stage / "DEBIAN").mkdir(parents=True)
    subprocess.run(["install", "-Ds", "-m755", binary, stage / "usr/bin/dockpiper"], check=True)
    for source, dest in [
        (f"data/{APP_ID}.desktop", share / "applications"),
        (f"data/{APP_ID}.svg", share / "icons/hicolor/scalable/apps"),
        ("README.md", doc),
    ]:
        subprocess.run(["install", "-Dm644", "-t", dest, ROOT / source], check=True)
    write_notices(doc, packages)
    with gzip.open(doc / "changelog.gz", "wb") as changelog:
        changelog.write((debian / "changelog").read_bytes())

    subprocess.run(["dpkg-shlibdeps", "dockpiper/usr/bin/dockpiper"], cwd=work, check=True)
    subprocess.run(["dpkg-gencontrol", "-Pdockpiper"], cwd=work, check=True)
    subprocess.run(["dpkg-deb", "--root-owner-group", "--build", stage, work], check=True)
    (archive,) = work.glob("*.deb")
    destination = DIST / archive.name
    archive.replace(destination)
    print(destination)


if __name__ == "__main__":
    os.umask(0o022)
    try:
        subprocess.run(["desktop-file-validate", ROOT / f"data/{APP_ID}.desktop"], check=True)
        binary, host = build()
        DIST.mkdir(exist_ok=True)
        with tempfile.TemporaryDirectory(dir=DIST) as directory:
            package(Path(directory), binary, host)
    except (OSError, subprocess.CalledProcessError) as error:
        raise SystemExit(f"Packaging failed: {error}") from error
