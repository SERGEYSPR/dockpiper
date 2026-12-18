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
src/app/inspection_view.rs
src/app/mod.rs
```

## Lifecycle

The component increments a selection generation, cancels old tasks, loads
inspect, and conditionally opens logs/stats. Every emitted message includes
container ID and generation. The component discards mismatches.

Logs use a bounded record/byte deque with an eviction counter. The selected
running container alone provides samples. Timestamp before UI throttling,
derive rates from consecutive valid samples and retain bounded chart history.
Update the numeric values and traces at most twice per second. Project logs
are separately owned by feature 008 with independent cancellation.

The GTK inspection hierarchy is constructed once and updated in place for the
current selection. Live detail, log, and stats delivery updates labels and text
buffers without replacing the active tab or its scrollable widgets. A new
selection intentionally resets the viewport.

## Test strategy

- Inspect normalization fixtures with missing fields.
- TTY and multiplexed log parsing.
- Buffer eviction and cancellation.
- CPU/memory calculation edge cases.
- Rapid-selection component test.
- Live-update active-tab and scroll-continuity graphical test.
- Diagnostic redaction test.
