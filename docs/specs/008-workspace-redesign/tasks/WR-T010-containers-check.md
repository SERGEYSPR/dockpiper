---
id: WR-T010
feature: 008-workspace-redesign
requirements: [WR-FR-004, WR-FR-005]
acceptance: [WR-AC-004, WR-AC-005]
depends_on: [WR-T009]
parallel: false
status: done
---

# Accept the first complete screen

[Task index](README.md) · [Requirements](../spec.md) · References [01](<../../../../references/Dockyard Container Management Dashboard-1.png>)

## Outcome

A reviewer can compare the redesigned Containers screen with reference 01 and verify both layouts.

## Expected changes

Capture the expanded fixture, narrow mode, an open menu, a dialog and recovery from stale data. Record intentional departures including missing bulk and per-row metrics. Check the revised WM scenarios.

**Files or modules**

- `docs/specs/008-workspace-redesign/evidence.md`
- `tests/`
- `docs/specs/002-workload-management/evidence.md`

## Verification

WR-AC-004, WR-AC-005 — Compare with the baseline at both sizes and the narrow test width. Refresh during keyboard navigation and after external removal. Measure the sidebar and check action focus and stable scroll.

## Done when

Evidence identifies each difference and no unresolved clipping, identity or lifecycle regression remains. Record the focused checks and results in [evidence](../evidence.md#wr-t010) or the linked change.
