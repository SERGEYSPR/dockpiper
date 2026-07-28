---
id: EI-T005
feature: 001-engine-inventory
requirements: [EI-FR-009, EI-FR-010, EI-FR-012, EI-FR-014]
acceptance: [EI-AC-005, EI-AC-006]
depends_on: [EI-T004]
parallel: false
status: in-progress
---

# Implement event synchronization and reconnection

## Outcome

External Docker changes update affected inventories, and daemon interruption
retains stale state until a full post-reconnect refresh succeeds.

## Expected changes

- Own the event stream in the synchronizer.
- Map actions to category invalidations and debounce bursts.
- Enforce one refresh per category with pending refresh coalescing.
- Add capped jittered reconnect and generation-safe cancellation.
- Reconcile the initial snapshot/event subscription boundary.

## Verification

- Event reduction, burst, stale generation, and shutdown unit tests.
- Real Engine external-create/remove event test.
- Daemon restart integration procedure.

## Done when

EI-AC-005 and EI-AC-006 pass without duplicate tasks or stale publication.

## Evidence

- Unit tests cover event burst coalescing, category refresh after an event,
  bounded reconnect delay, and a stream interruption that reconnects and
  refreshes a new generation.
- A shared-host external-create/remove event fixture and daemon-restart
  acceptance run remain pending; no user Docker resource was modified.
