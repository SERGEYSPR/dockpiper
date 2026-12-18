---
id: WM-T011
feature: 002-workload-management
requirements: [WM-FR-007, WM-FR-008, WM-FR-009, WM-FR-010, WM-FR-011, WM-FR-014, WM-FR-016, WM-FR-018]
acceptance: [WM-AC-004, WM-AC-005, WM-AC-006, WM-AC-009]
depends_on: [WM-T010]
parallel: false
status: implemented; real Engine lifecycle fixture pending
---

# Wire aligned row actions, dialogs, and feedback

## Outcome

Container and collapsed project rows expose their safe lifecycle/destructive
actions with stable in-flight presentation, focused confirmation, and accurate
partial-result feedback.

## Expected changes

- Map row action messages to current full-ID targets and eligibility.
- Keep project start, stop, and delete reachable while collapsed.
- Replace inline destructive confirmation with a modal dialog.
- Replace reserved result space with non-blocking visible feedback.
- Preserve authoritative refresh and feature 003 deletion barriers.

## Verification

Test eligible/disabled/in-flight actions, cancellation, immutable confirmed
targets, partial failure, project-plan preparation, and refresh results.

## Done when

No visual shortcut weakens the existing container or project safety contract.
