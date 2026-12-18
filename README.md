# Dockpiper

Dockpiper is a Linux desktop client for an existing local or SSH-connected
Docker Engine. It does not create or manage a VM, change Docker permissions,
or invoke the Docker CLI.

## Workspace

The app opens on **Containers**. Expand a Compose project with its chevron
or open the project name to see services, logs, a Compose file, networks and volumes.
Grouping uses the exact Compose project label. Standalone containers appear
last. Use **Ctrl K** to find a resource across pages, **F9** to focus
navigation and **Alt Left** to return from details.

- Inspect containers, follow logs and view live statistics for a selected
  running container. Visible running rows also show memory and CPU.
  A dash means a reading is unavailable or still being sampled.
  Overview summarizes inventory, recent events and
  measured disk usage when the Engine supplies it.
- Use **Files → Open path** on a container to list a directory or preview
  up to 64 KiB of UTF-8 text. Enter an absolute path or choose a row.
  Directory reads stop at 32 MiB, 4,096 archive entries or 512 displayed
  children. Try a more specific path for large directories. The Engine
  resolves intermediate links and can read mounted data and secrets.
  Link entries are unavailable. Leaving Files clears the read-only view.
- Use **Terminal → Open terminal** on a running container to start a shell
  as its configured user. Select `/bin/sh` or `/bin/bash` in **Settings → Terminal**.
  Only the visible screen is retained. Shift+Tab reaches **Close terminal**.
  Leaving the tab clears the screen and requests interrupt and EOF.
  Use `exit` to confirm shell termination. A broken connection can leave the
  shell running, and programs inside the container can keep their own history.
- In container or project **Logs**, use search and the project service
  filter to choose records. **Export…** freezes every matching retained
  record, including those outside the viewport. Review the counts and any
  missing history before choosing a new local file. Logs may contain secrets.
- Open **Compose file** and choose a local UTF-8 file up to 256 KiB for
  a read-only snapshot. The app never opens a project label path automatically,
  expands variables or follows includes. Leaving the tab clears the snapshot.
- Start or stop eligible containers individually or by project. Filters
  do not restrict a project action. To work on specific containers, check
  their rows and review the eligible targets before starting or stopping.
  Choose **Restart** from the actions
  menu to review running containers and confirm the interruption. Paused
  and stopped members stay untouched. Review the full target list before
  confirming removal. Project deletion stops and removes project containers
  and cleans up project-labelled networks. It preserves volumes and images.
- Choose **Containers → Run container** or **Images → Local → … → Run…**
  to start an existing local image. Review the redacted preview and choose
  **Run container**. Bind sources are paths on the Engine host. The Engine
  receives literal arguments and environment values. If start fails after
  creation, **Retry start** acts on the displayed container ID. Closing
  the form leaves that container in the inventory.
- Open **Images → Local → … → Tag** to give an image another local name.
  Enter a lowercase repository path or `127.0.0.1:port/path` and an explicit
  tag. Check the source ID and exact name before choosing **Add tag**.
  Existing names are rejected. Avoid changing the same tag concurrently
  from other clients because the Engine cannot reserve the name.
- Open **Images → Registry** to browse repositories and tags on a trusted
  anonymous HTTP Distribution v2 registry at `127.0.0.1:PORT`. The desktop
  and local Engine must reach the same registry. Review the exact tag and
  choose **Pull image**. Existing local tags are rejected. Cancellation can
  leave downloaded layers. On success, inspect the refreshed local image by ID.
- Open **Images → Local → … → Push** and select one local tag with a
  `127.0.0.1:PORT/path:tag` destination. Use **Tag** first if needed.
  Check the source ID and destination before choosing **Push image**.
  Existing registry tags are rejected. Avoid concurrent tag changes.
  Cancellation can leave layers or a published tag. Success shows the
  verified digest of a single-image manifest.
- In **Builds → New build**, enter a local tag and an absolute folder with
  a root Dockerfile. List extra relative file paths separated by commas.
  Review the snapshot before starting. **Rebuild** requires fresh inputs.
  The Linux Engine classic builder uses its native platform, disables RUN
  networking and may download base images or ADD URLs. The tag can be
  replaced. Use trusted inputs only. Never include secrets. Canceling a
  submitted build may leave layers or a completed tag.
- **Builds** lists the last 20 attempts from this app on the current
  connection. Search by tag, status, platform or attempt number. Expand
  a step for its output or open **Logs**. Output can contain secrets.
  History is held in memory and clears on connection replacement or exit.
- Choose **Volumes → Create volume** and enter an unused name. Use 2–255
  ASCII letters, digits, dots, underscores or hyphens, starting with a
  letter or digit. The app uses the local driver with default options
  and verifies a unique creation label before opening the volume.
- Select a local volume with default options and choose **Files → Read
  volume**. The app runs a temporary, network-isolated reader from its
  bundled image with the volume mounted read-only. Expand folders to load
  metadata and search loaded paths. Double-click to preview UTF-8 text
  up to 64 KiB or choose **Download file** to save an individual file
  of any size. Files may contain secrets or change during a read. Leaving
  Files closes the reader and removes its temporary container and image.
  Requires a Linux Engine with openat2 support and matching CPU architecture.
- Choose **Networks → Create network** for a local bridge outside Compose.
  Use an unused name and leave addresses blank for automatic IPv4 settings,
  or supply a private subnet with an optional allocation range and gateway.
  **Internal network** restricts external access. The app checks for
  overlapping subnets and opens the confirmed network by its full ID.
- On a user-defined local bridge, choose **Connect** to attach a running
  container or use the container row menu to **Disconnect**. Check both
  full IDs before confirming. Disconnecting can interrupt service. Avoid
  concurrent changes to the same attachment. Compose ownership stays unchanged.
- Inspect local images, named volumes and network attachments. Image and
  volume removal check for consumers, including stopped containers.
  Removing an unused named volume requires typing its exact name.

In **Settings**, test a Unix socket, save or reset the connection, change
auto-connect or choose an appearance. The saved socket takes precedence
over `DOCKER_HOST`, then discovery tries `$XDG_RUNTIME_DIR/docker.sock`
and `/var/run/docker.sock`. An unsupported override produces an error.

Dockpiper saves settings in `$XDG_CONFIG_HOME/dockpiper/settings.json` or
`~/.config/dockpiper/settings.json`. Until you save settings in Dockpiper,
it reads the previous `native-docker-desktop/settings.json` in the same
configuration root. The old file stays untouched.

## SSH connections

In **Settings → Connections → Connection profile**, choose **New SSH profile…**
or select a saved destination to edit. Enter a DNS name or IPv4 address, port,
Unix user and absolute Unix socket path. Use only a trusted Engine. Docker
access can grant full control of the host. Review uploads such as build
contexts before sending them. Bind paths and published ports refer to that
host. Registry browsing, pull and push are disabled over SSH.

You need OpenSSH and util-linux (`/usr/bin/ssh` and `/usr/bin/setpriv`),
an authorized key loaded in your SSH agent, a host key independently verified
in `$HOME/.ssh/known_hosts` and permission to forward to the remote socket.
For a nonstandard port, the known host name has the form `[host]:port`.
The app ignores SSH config files and never asks for passwords, saves keys,
forwards the agent or starts a remote command.

Choose **Test connection**, check the result, then **Save and switch**.
Cancel discards edits. Auto-connect starts off for a new selection.
A disconnected SSH profile stays selected. Choose **Local Engine** and
save to return to the local socket or discovery.

## Development

[rust-toolchain.toml](rust-toolchain.toml) pins Rust 1.100.1 with Clippy and
rustfmt. [Cargo.toml](Cargo.toml) requires Rust 1.100 or newer and uses the
2024 edition. The bundled volume reader needs a C compiler, Linux headers
and static libc at build time (on Debian or Ubuntu, install build-essential).

Run the Engine core checks without a graphical session.

```bash
cargo fmt --check
cargo clippy --locked --no-default-features --all-targets -- -D warnings
cargo test --locked --no-default-features
```

The desktop build uses Relm4’s GNOME 44 feature set. Install development
packages for GTK 4.10 or later, libadwaita 1.3 or later and GLib 2.76 or
later, including `glib-compile-resources`. Then run the application.

```bash
cargo run
```

### Build a Debian or Ubuntu package

Use the pinned Rust toolchain and a Debian or Ubuntu system with the library
versions listed above. Build on the target distribution and CPU architecture.
The package uses the build system's library names and minimum versions.

```bash
sudo apt install build-essential pkg-config libgtk-4-dev libadwaita-1-dev \
    libglib2.0-dev-bin desktop-file-utils dpkg-dev python3
./scripts/package-deb.py
```

The script runs the locked release build, validates the launcher and writes
`dist/dockpiper_<version>_<architecture>.deb`. It prints the archive path
on the last line. Run the build as your regular user. To install, use the
printed path, for example on amd64.

```bash
sudo apt install ./dist/dockpiper_0.1.0_amd64.deb
```

Launch **Dockpiper** from the applications menu or run `/usr/bin/dockpiper`.
The package recommends `openssh-client` and `util-linux` for SSH connections.
It leaves Docker installation, socket permissions and user settings alone.
Remove it with `sudo apt remove dockpiper`.

### Build and install for one user

To build the release binary alone, run `./scripts/build.sh`. Its default
output is `target/release/dockpiper`. For a per-user installation, ensure
`~/.local/bin` is on your desktop session's `PATH` and run the following commands.

```bash
./scripts/build.sh
share="${XDG_DATA_HOME:-$HOME/.local/share}"
install -Dm755 target/release/dockpiper "$HOME/.local/bin/dockpiper"
install -Dm644 data/io.github.dockpiper.desktop "$share/applications/io.github.dockpiper.desktop"
install -Dm644 data/io.github.dockpiper.svg "$share/icons/hicolor/scalable/apps/io.github.dockpiper.svg"
```

For example, Debian/Ubuntu systems generally provide `libgtk-4-dev` and
`libadwaita-1-dev`; Fedora systems provide `gtk4-devel` and
`libadwaita-devel`. Package installation and Docker socket access are explicit
administrator/user actions outside this application.

## Acceptance

The [workspace acceptance report](docs/specs/008-workspace-redesign/evidence.md#pa-007)
covers the [core checkpoint](docs/specs/008-workspace-redesign/evidence.md#wr-t035)
and [20 extension tasks](docs/specs/008-workspace-redesign/tasks/extensions.md).
See the [verification plan](docs/specs/008-workspace-redesign/plan.md)
for full build and test commands. Opt-in integration tests use the Docker CLI
to manage disposable fixtures and require a dedicated test Engine.
