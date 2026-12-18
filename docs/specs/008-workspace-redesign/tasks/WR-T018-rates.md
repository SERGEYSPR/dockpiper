---
id: WR-T018
feature: 008-workspace-redesign
requirements: [WR-FR-010]
acceptance: [WR-AC-010]
depends_on: [WR-T015]
parallel: false
status: done
---

# Derive a bounded time series from container statistics

[Task index](README.md) · [Requirements](../spec.md) · References [06](<../../../../references/Live container metrics for api-1-6.png>)

## Outcome

A selected running container has honest CPU, memory and byte-rate history over the observed interval.

## Expected changes

Timestamp samples before UI throttling. Bound per-selection history to five minutes and 600 points. Derive rates with checked counter deltas and elapsed time. Reset on generation change and leave gaps across resets.

**Files or modules**

- `src/domain/stats.rs`
- `src/docker/bollard.rs`
- `src/sync.rs`
- `src/app/mod.rs`

## Verification

WR-AC-010 — Use synthetic time to test a 2048-byte delta over two seconds, first sample, missing fields, nonpositive time, resets, CPU above 100%, eviction and a new selection.

## Done when

The valid delta yields 1024 B/s and no invalid interval produces a misleading zero or spike. Record the focused checks and results in [evidence](../evidence.md#wr-t018) or the linked change.
