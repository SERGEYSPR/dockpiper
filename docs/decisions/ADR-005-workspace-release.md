# ADR-005 · GTK workspace and expanded first release

Accepted by the maintainer on 2026-12-15. Constitution 1.1.0.

The maintainer requested all 55 tasks in one release. Several references require
capabilities excluded by the initial inventory and inspection plan. This amendment
puts those operations behind explicit user actions and separate contracts.
GTK 4, libadwaita, Relm4, Tokio, Bollard and the native Linux target remain.

1. Feature 001 retains local discovery. An explicitly selected, verified SSH profile can tunnel the Engine API to a remote Unix socket. Never silently change endpoint or run a Docker CLI.
2. Features 002 and 004 retain their selected inspection stream and lifecycle rules. A separate bounded sampler, explicit export, creation, restart, batch start/stop, file viewing and terminal sessions extend them.
3. Feature 003 keeps its exact confirmed deletion scope. Added network operations cannot change ownership rules.
4. Features 005 and 006 retain non-forced removal and usage checks. Registry, build, volume creation and read-only access have independent operations.
5. Feature 007 includes the expanded UI and its dependencies in release convergence. Feature 008 owns the [extension contract](../specs/008-workspace-redesign/contracts/extensions.md) and acceptance for PR-012.

The core is checked at WR-T035, then extended and checked again after WR-T055.
The risks are additional external writes, background streams and exposure of
private context. Explicit target review, bounded lifetime, endpoint isolation,
verified transport, cancellation and exclusion from diagnostics apply throughout.
