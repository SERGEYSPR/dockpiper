---
id: WR-T017
feature: 008-workspace-redesign
requirements: [WR-FR-009]
acceptance: [WR-AC-009]
depends_on: [WR-T015]
parallel: false
status: done
---

# Build the shared dark log viewer

[Task index](README.md) · [Requirements](../spec.md) · References [03](<../../../../references/Storefront compose project logs-3.png>), [06](<../../../../references/Live container metrics for api-1-6.png>)

## Outcome

Users can filter and follow single-container logs without losing text selection or reading position.

## Expected changes

Provide one toolbar and a selectable monospaced console with aligned timestamp, stream and message. Preserve stdout and stderr, clear, follow, eviction count, history end and stream failure. Leave a source-label slot for project logs.

**Files or modules**

- `src/app/inspection_view.rs`
- `src/domain/logs.rs`
- `src/app/style.css`

## Verification

WR-AC-009 — Exercise 500 historical lines, follow, long UTF-8 lines, manual scroll, buffer eviction and disconnect. Open a stopped container and verify no live follow starts.

## Done when

The record and byte bounds hold and incoming entries do not force a reader back to the tail. Record the focused checks and results in [evidence](../evidence.md#wr-t017) or the linked change.
