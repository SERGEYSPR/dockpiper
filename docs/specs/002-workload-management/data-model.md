# Data Model 002: Workload Management

## Keys

```text
WorkloadKey
  ├── ComposeProject(ComposeProjectName)
  └── Standalone

ComposeProjectName(String)
ComposeServiceName(String)
```

Project identity is the exact label value. Sorting may case-fold a separate
display key but never merges identities.

## Group

```text
ComposeProjectGroup
  ├── key
  ├── display_name
  ├── members: [ContainerSummary]
  ├── service_counts
  ├── running_count
  ├── stopped_count
  ├── unhealthy_count
  ├── transitioning_count
  ├── state: GroupState
  └── eligibility: GroupActionEligibility
```

## Action eligibility

```text
ContainerActionEligibility
  ├── can_start
  ├── can_stop
  ├── can_remove
  └── reasons

GroupActionEligibility
  ├── start_targets
  ├── stop_targets
  └── reasons
```

Startable is limited to `Created` and `Exited`. Removal requires a non-running,
non-transitioning state. Unknown states are not removable.

## Results

```text
TargetActionResult
  ├── container_id
  ├── display_name
  ├── action
  ├── outcome: Succeeded | Skipped | Failed | Cancelled
  └── error?

BatchActionResult
  ├── requested_at
  ├── completed_at
  ├── targets
  └── overall: Success | CompletedWithErrors | Cancelled
```

## UI continuity

Expansion is keyed by exact project key. Selection is keyed by full container
ID or project key. Reconciliation removes only keys that no longer exist.

## Invariants

- Each container ID occurs once in the complete workload tree.
- Missing service metadata never causes data loss.
- An empty target list never becomes a successful daemon batch.
- Batch results retain every requested target.

