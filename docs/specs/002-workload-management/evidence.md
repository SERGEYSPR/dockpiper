# Implementation Evidence 002: Workload Management

Recorded: 2026-07-29

## Implemented scope

- Exact Compose grouping by `com.docker.compose.project`; missing or empty
  labels remain in Standalone. Missing service metadata displays as `Unknown
  service`.
- Deterministic project and member ordering, project state/count derivation,
  and conservative lifecycle eligibility in a GTK-independent domain module.
- Search across project, service, name, image, full ID, and short ID, with
  stable project expansion, container selection, and scroll restoration across
  inventory replacement.
- Start, stop, and non-forced individual removal through full container IDs.
  Removal has an exact-name/short-ID confirmation and preserves volumes.
- Bounded-concurrency project start/stop, one result per immutable target, and
  authoritative container refresh after every action.
- Fresh-inventory and in-flight guards prevent controls from acting on stale,
  unavailable, transitioning, or already-active targets.

## Automated evidence

The following passed on this host:

```text
cargo fmt --check
cargo check --features ui
cargo clippy --all-targets -- -D warnings
cargo test
RUN_DOCKER_INTEGRATION=1 cargo test --test engine_inventory -- --nocapture
```

The suite includes pure classifier/search/eligibility tests, event/reconnect
tests, and a bounded batch test proving ordered target results and explicit
partial failure. The opt-in Engine inventory test only reads existing Docker
state; it does not create, start, stop, or remove resources.

## Remaining acceptance evidence

- Run an interactive graphical-session smoke test for keyboard navigation,
  accessible names, confirmation, selection, expansion, and scroll continuity.
- Run an opt-in unique-label Engine lifecycle fixture that creates its own
  disposable standalone and Compose containers, verifies start/stop/non-forced
  removal and group partial failure, then removes only its exact resources.
- Verify external Docker events preserve an active search and selected expanded
  workload in a graphical session.

These are evidence gaps; no Docker permission, daemon, or host configuration
changes were made.
