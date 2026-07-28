# Implementation Plan 004: Container Inspection

## Summary

Create a selection-owned details component. Normalize inspect data, stream logs
into a bounded model, derive throttled statistics, and cancel every operation
when its selection generation becomes obsolete.

## Constitution check

- Read-only capability: pass.
- Domain boundary: inspect/log/stats types normalized before UI.
- Sensitive diagnostics: redaction required.
- Bounded resources and cancellation: required.

## Source boundaries

```text
src/domain/container_details.rs
src/domain/logs.rs
src/domain/stats.rs
src/docker/container_inspect.rs
src/features/container_details/
├── component.rs
├── overview.rs
├── logs.rs
├── stats.rs
└── inspect_json.rs
```

## Lifecycle

The component increments a selection generation, cancels old tasks, loads
inspect, and conditionally opens logs/stats. Every emitted message includes
container ID and generation. The component discards mismatches.

Logs use a bounded record/byte deque with an eviction counter. Stats retain only
the previous sample required for rate calculations and publish at a throttled
interval.

## Test strategy

- Inspect normalization fixtures with missing fields.
- TTY and multiplexed log parsing.
- Buffer eviction and cancellation.
- CPU/memory calculation edge cases.
- Rapid-selection component test.
- Diagnostic redaction test.

