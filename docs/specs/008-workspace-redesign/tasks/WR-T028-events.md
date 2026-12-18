---
id: WR-T028
feature: 008-workspace-redesign
requirements: [WR-FR-014]
acceptance: [WR-AC-014]
depends_on: [WR-T027]
parallel: false
status: done
---

# Retain recent local events for Overview

[Task index](README.md) · [Requirements](../spec.md) · References [10](<../../../../references/Dockyard overview dashboard-10.png>)

## Outcome

Recent events show a bounded, session-local history without a second subscription.

## Expected changes

Project the existing event feed into a sanitized ring of 100 records. Display the latest four with action text, identity and time. Handle replay, unknown actions, removed targets and connection changes.

**Files or modules**

- `src/domain/event.rs`
- `src/sync.rs`
- `src/app/overview_view.rs`

## Verification

WR-AC-014 — Replay duplicate and distinct same-second events, burst 150 events and change endpoint. Check no arbitrary attributes leak and invalidation still coalesces correctly.

## Done when

History stays bounded and cannot mix two Engines or interfere with inventory refresh. Record the focused checks and results in [evidence](../evidence.md#wr-t028) or the linked change.
