---
id: WM-T005
feature: 002-workload-management
requirements: [WM-FR-009, WM-FR-010, WM-FR-011, WM-NFR-001]
acceptance: [WM-AC-006]
depends_on: [WM-T004]
parallel: false
status: implemented; real Engine lifecycle fixture pending
---

# Implement bounded project start and stop

## Outcome

Project controls act on applicable existing members with bounded concurrency
and retain one outcome per target.

## Expected changes

- Implement immutable batch input and bounded coordinator.
- Record succeeded, skipped, failed, and cancelled target results.
- Render overall success or completion-with-errors accurately.
- Refresh authoritative container state after the batch.

## Verification

Test all success, all skipped, one/multiple failure, disappearance, cancellation,
and generation change.

## Done when

WM-AC-006 passes and no partial batch is presented as complete success.
