---
id: WM-T004
feature: 002-workload-management
requirements: [WM-FR-007, WM-FR-008, WM-FR-011, WM-FR-014, WM-NFR-002]
acceptance: [WM-AC-004, WM-AC-005]
depends_on: [WM-T002]
parallel: true
status: implemented; real Engine lifecycle fixture pending
---

# Implement individual start, stop, and safe removal

## Outcome

Eligible rows start or stop exact existing containers and remove only confirmed
non-running containers without force or volume deletion.

## Expected changes

- Extend the gateway per `workload-actions.md`.
- Add row in-flight state and authoritative refresh.
- Add exact-target removal confirmation.
- Normalize not-found, conflict, timeout, and cancellation outcomes.

## Verification

- Mock component/action tests for every allowed and disabled state.
- Real Engine fixture for start, stop, and non-forced removal.

## Done when

WM-AC-004 and WM-AC-005 pass and no unsupported deletion option is reachable.
