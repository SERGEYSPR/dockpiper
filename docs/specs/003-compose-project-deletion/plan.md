# Implementation Plan 003: Compose Project Deletion

## Summary

Add project-network association, immutable deletion planning, explicit
confirmation, and a persisted phased executor. Containers are stopped and
removed before exact confirmed project networks are removed.

## Constitution check

- Explicit destructive scope: pass through immutable plan and confirmation.
- No force: required by gateway contract.
- Preserve host state: volumes/images/external networks excluded.
- Safety before convenience: phase barriers and membership validation.
- Traceability: every phase has acceptance scenarios and integration fixtures.

## Source boundaries

```text
src/domain/project_deletion.rs       plan, phases, outcomes, invariants
src/domain/project_networks.rs       exact label ownership selection
src/docker/network_actions.rs        inspect/remove exact network
src/features/workloads/delete/
├── coordinator.rs                   state machine owner
├── confirmation.rs                  target preview
└── results.rs                       persisted phase results and retry
```

## State machine

```text
Refreshing
  → AwaitingConfirmation
  → StoppingContainers
  → RevalidatingMembership
  → RemovingContainers
  → VerifyingContainersAbsent
  → RemovingNetworks
  → Completed

Any phase → Failed | Cancelled | ReconciliationRequired
```

### Barriers

- Stop barrier: any failed stop prevents all container deletion.
- Membership barrier: any new unconfirmed project container requires new
  confirmation.
- Container barrier: any failed removal or remaining project container prevents
  all network deletion.

Not-found on an exact confirmed target is recorded as already absent and may be
treated as a successful terminal outcome when authoritative refresh agrees.

## Recovery

The coordinator persists its immutable plan and completed phase outcomes in
application state for the process lifetime. After disconnect, it performs an
authoritative refresh and derives whether continuation is safe. It never claims
rollback for accepted Engine mutations.

Network retry uses only previously confirmed failed network IDs and rechecks
their IDs and exact project labels. Missing networks become already absent.

## UI

The project row exposes `Delete project`, not `Remove containers`. Confirmation
lists:

- active and stopped containers;
- project-labelled networks;
- preserved volumes, images, and external/unlabelled networks statement.

Results are phase-grouped and remain visible after the project row disappears.

## Test strategy

- Pure state-machine transition tests.
- Ownership selector tests with labelled and attached external networks.
- Mock gateway phase failure matrix.
- Real Compose fixture verifying default-down resource scope.
- Race fixtures for new member and external network endpoint.

