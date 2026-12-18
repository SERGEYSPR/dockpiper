---
id: WR-T007
feature: 008-workspace-redesign
requirements: [WR-FR-004]
acceptance: [WR-AC-004]
depends_on: [WR-T006]
parallel: false
status: done
---

# Define grouped and flat workload rows

[Task index](README.md) · [Requirements](../spec.md) · References [01](<../../../../references/Dockyard Container Management Dashboard-1.png>)

## Outcome

Each matching container appears once in grouped and flat modes with accurate totals.

## Expected changes

Preserve canonical grouping. Order projects deterministically, followed by a presentation-only Standalone section. Add status filtering and flat mode. Use full groups for action eligibility and separate remembered from search-induced expansion.

**Files or modules**

- `src/domain/workloads.rs`
- `src/app/workload_view.rs`

## Verification

WR-AC-004 — Test case-distinct names, a real project named Standalone, replicas, missing service labels, stopped-only groups and search plus status. Clear filters and compare expansion and counts.

## Done when

Every visible ID occurs once. Filtered results cannot redefine group operations. Record the focused checks and results in [evidence](../evidence.md#wr-t007) or the linked change.
