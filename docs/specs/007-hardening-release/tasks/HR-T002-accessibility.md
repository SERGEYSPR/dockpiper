---
id: HR-T002
feature: 007-hardening-release
requirements: [HR-FR-010]
acceptance: [HR-AC-006]
depends_on: [WM-T007, PD-T007, CI-T005, IM-T004, VM-T004]
parallel: true
status: planned
---

# Complete cross-feature keyboard and accessibility behavior

## Outcome

Every first-release navigation item, row, action, confirmation, result, and
status is keyboard reachable and has a meaningful accessible name/state.

## Expected changes

- Audit focus order, activation, restoration, and visible focus.
- Add accessible labels, descriptions, expanded/busy/disabled states.
- Ensure errors and status changes do not rely only on color.
- Record GNOME and KDE accessibility smoke results.

## Verification

Keyboard-only journey through every acceptance flow and screen-reader spot
checks on supported desktops.

## Done when

HR-AC-006 passes with no inaccessible first-release action.

