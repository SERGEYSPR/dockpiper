# Implementation Evidence 001: Engine Inventory

Recorded: 2026-07-29

## Implemented scope

- Rust 1.86 Cargo project with a feature-gated GTK4/libadwaita/Relm4 shell.
- Local Unix endpoint precedence, explicit rejection of remote endpoint forms,
  API negotiation, and safe typed connection errors.
- Application-owned normalized resource models and read-only Bollard adapter.
- Concurrent all-container/image/volume/network snapshot loading with
  category-local freshness and failure preservation.
- Event-driven category invalidation, 250 ms coalescing, deduplicated manual
  refresh, cancellation, and bounded reconnect with generation protection.

## Automated evidence

The following passed on this host:

```text
cargo fmt --check
cargo clippy --no-default-features --all-targets -- -D warnings
cargo test --no-default-features
RUN_DOCKER_INTEGRATION=1 cargo test --no-default-features --test engine_inventory -- --nocapture
```

The core suite contains 13 unit tests, including endpoint precedence,
unsupported endpoints, snapshot preservation, event debounce, partial category
failure, event refresh, and reconnect/new-generation behavior. The opt-in
integration test connected to the local Engine and read normalized inventories
without creating, stopping, or deleting Docker resources.

## Remaining acceptance evidence

- `cargo check --features ui`, default-feature clippy, and default-feature
  tests pass. An interactive graphical-session and keyboard smoke run remains
  pending.
- Rootless socket selection and permission-denied guidance need a host that
  provides those conditions.
- A uniquely labelled external-create/remove fixture and controlled daemon
  restart need to be run before EI-AC-005 and EI-AC-006 can be closed.

These are verification gaps, not a reason to change Docker permissions or run
the application with elevation.
