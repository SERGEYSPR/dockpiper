# Native Docker Desktop

A Linux desktop client for an existing local Docker Engine. It does not create
or manage a VM, change Docker permissions, or invoke the Docker CLI.

## Development

The Engine core is intentionally testable without a graphical session:

```bash
cargo fmt --check
cargo clippy --no-default-features --all-targets -- -D warnings
cargo test --no-default-features
```

To build the GTK application, install the GTK4 and libadwaita development
packages supplied by your distribution, then run:

```bash
cargo run
```

For example, Debian/Ubuntu systems generally provide `libgtk-4-dev` and
`libadwaita-1-dev`; Fedora systems provide `gtk4-devel` and
`libadwaita-devel`. Package installation and Docker socket access are explicit
administrator/user actions outside this application.

## R1 scope

R1 connects only to local Unix Docker sockets and displays read-only inventory
for containers, images, volumes, and networks. Remote, SSH, TCP, and TLS
endpoints are rejected. See [the feature specification](docs/specs/001-engine-inventory/spec.md).
