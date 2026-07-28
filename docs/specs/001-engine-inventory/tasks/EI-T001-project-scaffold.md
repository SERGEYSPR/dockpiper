---
id: EI-T001
feature: 001-engine-inventory
requirements: [EI-FR-001, EI-NFR-001]
acceptance: [EI-AC-001]
depends_on: []
parallel: false
status: in-progress
---

# Create the Rust and GTK project scaffold

## Outcome

A clean checkout builds and launches a responsive empty application shell
without requiring Docker.

## Expected changes

- Initialize Cargo, locked dependencies, and the documented minimum Rust version.
- Add GTK 4, libadwaita, Relm4, Tokio, Serde, Bollard, and tracing.
- Create root application component, navigation placeholders, resources,
  desktop metadata, and development prerequisites.
- Add format, clippy-with-warnings-denied, and test commands.

## Verification

- Run format, clippy, and unit-test commands.
- Launch with no Docker socket and confirm the window remains responsive.

## Done when

The build is reproducible, the shell launches disconnected, and no blocking
work runs on the GTK main thread.

## Evidence

- Cargo scaffold, Linux desktop metadata, feature-gated Relm4 shell, and
  documented GTK/libadwaita prerequisites are present.
- Core format, clippy, tests, and `cargo check --features ui` pass. An
  interactive desktop smoke run remains pending on a graphical session.
