---
id: CI-T003
feature: 004-container-inspection
requirements: [CI-FR-008, CI-FR-009, CI-FR-010, CI-NFR-002]
acceptance: [CI-AC-005, CI-AC-006]
depends_on: [CI-T001]
parallel: true
status: implemented
---

# Implement selected-container runtime statistics

## Outcome

A selected running container displays throttled optional CPU, memory, network,
and block-I/O values, and no stats task survives selection loss.

## Expected changes

- Extend gateway with cancellable stats.
- Implement counter-delta calculations and missing-field handling.
- Throttle presentation updates.
- Open only for selected running state and cancel otherwise.

## Verification

Calculation fixtures for zero/missing deltas and lifecycle tests for rapid
selection and stop events.

## Done when

CI-AC-005 and stats portion of CI-AC-006 pass.

Implementation note: only a selected running container opens a stats stream;
counter-derived values remain unavailable when source fields or deltas are absent
and delivery is throttled to two UI updates per second.
