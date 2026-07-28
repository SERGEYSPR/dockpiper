---
id: WM-T006
feature: 002-workload-management
requirements: [WM-FR-012, WM-FR-013, WM-FR-014, WM-NFR-003]
acceptance: [WM-AC-007]
depends_on: [WM-T003, WM-T005]
parallel: false
status: implemented; keyboard and assistive-technology smoke pending
---

# Preserve UI continuity and complete workload accessibility

## Outcome

Refreshes preserve valid expansion, selection, scroll, and search state, and all
workload controls are reachable and named for assistive technology.

## Expected changes

- Reconcile project/container keys across inventory replacement.
- Preserve scroll anchors and selected details target.
- Add keyboard traversal, focus restoration, and accessible labels.
- Explain disabled actions without relying only on color.

## Verification

Run refresh continuity component tests and keyboard/screen-reader manual checks.

## Done when

WM-AC-007 passes under repeated unrelated event refreshes.
