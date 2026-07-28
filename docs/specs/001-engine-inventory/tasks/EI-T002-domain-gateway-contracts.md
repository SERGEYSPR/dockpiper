---
id: EI-T002
feature: 001-engine-inventory
requirements: [EI-FR-008, EI-NFR-002, EI-NFR-003, EI-NFR-004]
acceptance: []
depends_on: [EI-T001]
parallel: false
status: done
---

# Implement inventory domain and gateway contracts

## Outcome

Application-owned IDs, resource summaries, snapshots, freshness, connection
states, and gateway errors compile without GTK or Bollard dependencies.

## Expected changes

- Implement the models in `data-model.md`.
- Implement the read/stream interfaces in `contracts/docker-gateway.md`.
- Add adapter conversion boundaries and fixture builders.
- Preserve unknown states and optional fields safely.

## Verification

- Unit-test IDs, state fallbacks, snapshot invariants, and error categories.
- Add a dependency check proving domain modules do not import GTK or Bollard.

## Done when

All later components can compile against a mock gateway and no client-library
model crosses the boundary.

## Evidence

- `src/domain` contains application-owned IDs, summaries, snapshots,
  freshness, connection states, and error kinds.
- `src/docker/gateway.rs` is the only product-facing Engine contract; mock
  gateway tests compile without GTK models crossing the boundary.
- `cargo clippy --no-default-features --all-targets -- -D warnings` and
  `cargo test --no-default-features` pass.
