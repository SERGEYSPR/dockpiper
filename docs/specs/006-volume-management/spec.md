# Feature Specification 006: Volume Management

Status: Implemented; graphical acceptance evidence in progress
Roadmap: [R6](../../product/roadmap.md)  
Product requirements: PR-009, PR-011

## Intent

List and inspect existing named volumes and allow confirmed, non-forced removal
only when the current inventory shows no attached container.

## User stories

- `VM-US-001` (P1): As a user, I can understand named-volume metadata and which
  running or stopped containers use it.
- `VM-US-002` (P1): As a user, I can remove an unused named volume after a
  permanent-data warning.

## Functional requirements

- `VM-FR-001`: The system shall list Engine-reported named volumes with name,
  driver, mount point, created time, labels, options, scope, and status when
  available.
- `VM-FR-002`: The system shall derive attached container names and destination
  paths from all running and stopped container mounts.
- `VM-FR-003`: Bind mounts and host paths shall not appear as deletable named
  volumes.
- `VM-FR-004`: Removal shall be disabled when the current inventory shows any
  attached container.
- `VM-FR-005`: Removal shall require exact-name confirmation and a permanent
  data-loss warning.
- `VM-FR-006`: Removal shall be non-forced.
- `VM-FR-007`: Engine conflicts shall remain authoritative when attachment
  races local preflight.
- `VM-FR-008`: No container or project deletion shall remove a volume as a side
  effect.

## Acceptance scenarios

- `VM-AC-001`: A volume attached to a stopped container displays that usage and
  cannot be removed.
- `VM-AC-002`: A bind mount appears in container details but not as a named
  volume row.
- `VM-AC-003`: An unused volume can be removed only after exact confirmation.
- `VM-AC-004`: A new attachment after confirmation produces a conflict and the
  volume remains.
- `VM-AC-005`: Compose project deletion leaves its named volume visible.

## Exclusions from this slice

- Volume creation, prune, browse, backup, restore, clone, or bulk removal.
- Direct access to files beneath the volume mount point.
- Anonymous-volume deletion.

## Release integration

WX-FR-049–050 own creation and read-only access. Direct host path access remains prohibited. See the [extension requirements](../008-workspace-redesign/extensions.md).
