---
id: CI-T002
feature: 004-container-inspection
requirements: [CI-FR-005, CI-FR-006, CI-FR-007, CI-FR-010, CI-NFR-001]
acceptance: [CI-AC-002, CI-AC-003, CI-AC-004]
depends_on: [CI-T001]
parallel: true
status: implemented
---

# Implement bounded historical and follow logs

## Outcome

The selected container displays decoded historical logs and optional follow
output in a bounded, searchable buffer with visible eviction.

## Expected changes

- Extend gateway with cancellable logs stream.
- Parse TTY and multiplexed frames.
- Implement record/byte bounds, eviction count, search, clear, and copy.
- Stop streams on selection/view/connection lifecycle changes.

## Verification

Frame fixtures, stopped/running behavior, buffer eviction, cancellation, and
long-stream memory test.

## Done when

CI-AC-002 through CI-AC-004 pass.

Implementation note: logs use the Engine API with stdout/stderr channels,
historical requests, optional follow for running containers, and a bounded
record/byte buffer with visible eviction count.
