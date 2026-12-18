---
id: WR-T036
feature: 008-workspace-redesign
requirements: [WX-FR-036]
acceptance: [WX-AC-036]
depends_on: [WR-T010, WR-T018]
parallel: false
status: done
---

# Sample CPU and memory for visible rows

[Task index](extensions.md) · [Requirements](../extensions.md) · References [01](<../../../../references/Dockyard Container Management Dashboard-1.png>)

Approved for this release under the [extension contract](../contracts/extensions.md).

## Outcome

Visible running rows show recent CPU and memory within an explicit request budget.

## Expected changes

Amend WM exclusions and CI-FR-008 before introducing bounded, cancellable visible-row sampling. Define stale and unavailable cells and protect the main observation stream.

**Files or modules**

- `src/sync.rs`
- `src/domain/stats.rs`
- `src/app/workload_view.rs`

## Verification

WX-AC-036 — Scroll a large inventory and count active requests. Change page and endpoint. Compare one row with a selected-container sample.

## Done when

The approved budget holds and stopped or missing samples never imply measured zero. Record the focused checks and results in [evidence](../evidence.md#wr-t036) or the linked change.
