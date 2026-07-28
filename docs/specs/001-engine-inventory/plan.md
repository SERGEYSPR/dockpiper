# Implementation Plan 001: Engine Inventory

## Summary

Create the Rust/GTK application shell and a read-only Docker integration layer.
Resolve a local Unix endpoint, normalize Docker resources, publish atomic
snapshots, and remain synchronized through events and reconnection.

## Technical context

- Language: Rust, minimum supported version recorded during scaffolding.
- UI: GTK 4, libadwaita, Relm4.
- Async: Tokio.
- Docker client: Bollard.
- Diagnostics: tracing.
- Target: supported Linux desktops using Wayland or X11.
- Storage: application settings only; no database.

## Constitution check

- Native Engine, no VM: pass.
- No elevated GUI: pass.
- Least capability: read-only slice.
- Domain boundary: normalized models and gateway traits required.
- Testability: mock gateway plus real Engine acceptance fixtures.
- Simplicity: one application process; no helper service.

## Source boundaries

```text
src/
├── main.rs
├── app/                 root Relm4 component and navigation
├── domain/              normalized IDs, resources, errors, snapshots
├── docker/
│   ├── endpoint.rs      endpoint resolution
│   ├── gateway.rs       product-facing trait
│   ├── bollard.rs       adapter and conversions
│   └── sync.rs          snapshot, events, reconnect lifecycle
└── features/
    ├── workloads/
    ├── images/
    └── volumes/         read-only placeholders in this feature
```

## Connection flow

1. Root component starts in disconnected/loading state.
2. Endpoint resolver returns one selected candidate or a typed error.
3. Gateway pings and negotiates Engine version.
4. Synchronizer concurrently loads resource categories.
5. Store atomically publishes a generation-tagged snapshot.
6. Event subscription starts from an appropriate boundary.
7. Events invalidate categories and coalesced refreshes publish new snapshots.
8. Stream failure retains state, disables mutations, and starts reconnect.

To close the initial snapshot/event race, record the Engine time or event
boundary before or immediately around snapshot acquisition when supported, then
subscribe from that point; otherwise follow subscription with a bounded
reconciliation refresh.

## Error strategy

Map adapter failures to the error contract. Preserve source chains for local
diagnostics while exposing safe user messages. Category refresh failure updates
freshness metadata without replacing valid prior data with empty state.

## Concurrency strategy

- One synchronizer owns all Engine background tasks.
- One refresh per category is active.
- Duplicate invalidations set a pending bit.
- Every task carries the connection generation.
- UI ignores messages from older generations.
- Shutdown cancellation is awaited with a short bounded deadline.

## Test strategy

- Unit: endpoint precedence, state normalization, freshness, event reduction.
- Adapter: mock HTTP-over-Unix responses and error mapping.
- Integration: rootful/rootless local Engine when available.
- UI: disconnected and connected-empty shell smoke tests.

## Completion gate

All EI requirements map to tasks and EI acceptance scenarios pass before R1 is
marked done.

