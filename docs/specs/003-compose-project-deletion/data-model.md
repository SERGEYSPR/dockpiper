# Data Model 003: Compose Project Deletion

## Immutable plan

```text
ComposeProjectDeletionPlan
  ├── plan_id
  ├── project_key
  ├── connection_generation
  ├── inventory_captured_at
  ├── containers: [ConfirmedContainerTarget]
  └── networks: [ConfirmedNetworkTarget]
```

Targets store exact immutable Engine IDs plus confirmation-time display names
and labels. Display names never replace IDs.

## Phases

```text
DeletionPhase
  ├── Refresh
  ├── StopContainers
  ├── RevalidateMembership
  ├── RemoveContainers
  ├── VerifyContainersAbsent
  ├── RemoveNetworks
  └── Complete
```

## Outcomes

```text
DeletionTargetResult
  ├── phase
  ├── resource_kind: Container | Network
  ├── resource_id
  ├── display_name
  ├── outcome: Succeeded | AlreadyAbsent | Skipped | Failed | Cancelled
  └── error?

ProjectDeletionResult
  ├── plan
  ├── current_phase
  ├── target_results
  ├── overall_state
  └── remaining_retry_targets
```

## Invariants

- Plan targets never grow after confirmation.
- A plan is valid only for its connection generation.
- No container removal begins after a stop failure.
- No network removal begins while any project container remains.
- Only exact confirmed network IDs with matching project labels are removed.
- Retry targets are a subset of the confirmed plan.
- Volumes and images cannot be represented as deletion targets.

