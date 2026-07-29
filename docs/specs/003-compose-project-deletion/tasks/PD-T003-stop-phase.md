---
id: PD-T003
feature: 003-compose-project-deletion
requirements: [PD-FR-007, PD-FR-008, PD-FR-014, PD-NFR-001, PD-NFR-002]
acceptance: [PD-AC-001, PD-AC-004]
depends_on: [PD-T002]
parallel: false
status: implemented; real Engine stop fixture pending
---

# Implement the graceful stop phase and barrier

## Outcome

The executor stops all active confirmed containers, records every result, and
prevents all deletion when any required stop fails.

## Expected changes

- Implement coordinator ownership and one-operation-per-project guard.
- Skip already stopped targets explicitly.
- Record accepted requests and cancellation honestly.
- Add the stop barrier and authoritative post-stop refresh.

## Verification

Test all stopped, mixed, one/multiple failure, timeout, cancellation, not-found,
and disconnect cases.

## Done when

PD-AC-004 passes and no container removal call can cross a failed stop barrier.
