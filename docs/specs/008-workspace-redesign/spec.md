# 008 · Workspace redesign

**Core implementation baseline** · [Implementation tasks](tasks/README.md) · [Plan](plan.md) · [Reference map](research.md)

This cross-feature specification covers the local Linux client in PR-001 through PR-011.
The current [product scope](../../product/spec.md) and owning feature specifications
remain authoritative for resource operations. [Approved extensions](extensions.md) extend the core under PR-012 in this release.

## User stories

1. **P1** As an operator I can quickly locate a workload, understand its state and operate the intended target from a compact table.
2. **P1** As an operator I can inspect local resources, logs and measurements without losing context when the inventory changes.
3. **P2** As an operator I can move between projects, networks and related resources, review local activity and diagnose my connection.
4. **P2** As a keyboard user I can find resources and recover from errors across widths and appearance preferences.

## Requirements and acceptance

### Baseline

- `WR-FR-001` The core checkpoint shall preserve the current application identity, local-only Engine boundary and existing mutation scope.
- `WR-AC-001` Review the old and new hierarchy, theme and observation rules side by side. Each conflict has a recorded resolution and no excluded control is enabled.

### Shell

- `WR-FR-002` At a fixed window size the navigation rail shall remain the same width across destinations and socket paths. The current page, connection state and keyboard focus shall be visible in each theme.
- `WR-AC-002` Switch from Containers to Volumes with both long and short endpoints. The content edge changes by at most one logical pixel. Enlarged text and high contrast leave navigation usable.

### Context and feedback

- `WR-FR-003` Back shall restore the original filter, focus and scroll where possible. Loading, no matches, empty inventory, stale data and failures shall be distinguishable. Errors shall retain their target and recovery action.
- `WR-AC-003` Open a filtered row, navigate away and return after an external update. The filter survives. If the selected item vanished, focus returns to the list. A stale category disables unsafe changes and leaves unrelated categories usable.

### Workload inventory

- `WR-FR-004` Grouped mode shall show exact Compose projects and a final Standalone section. Flat mode shall show each matching container once. Search and status filters shall preserve expansion preferences, identity and full group scope.
- `WR-AC-004` Expand two projects, filter to stopped containers, toggle grouping, clear filters and refresh. All eight fixture containers return once, six running and two stopped, with aligned columns and preserved expansion.

### Lifecycle

- `WR-FR-005` Start and stop shall remain available on eligible targets including collapsed mixed projects. Deletion shall retain existing confirmation, preservation, partial-result and retry rules on every entry path.
- `WR-AC-005` Cancel a stopped-container removal, start eligible members of a mixed group and simulate partial project network cleanup. No canceled target changes and only the eligible remainder is offered for retry.

### Images

- `WR-FR-006` The local inventory shall show one row per immutable image, usage including stopped containers, all tags and dangling state. Details shall expose metadata and the exact removal reference.
- `WR-AC-006` Inspect a multi-tag image used by a stopped container. Removal is disabled. Remove an eligible reference and distinguish untagged references from deleted content.

### Volumes

- `WR-FR-007` Search and selected details shall coexist when space permits. Details shall show available metadata and all named-volume attachments. Removal shall require an unused named volume and exact confirmation.
- `WR-AC-007` Switch between volumes while details load, resize, then attach a stopped container. The selected volume remains correct and removal is unavailable. A conflicting new attachment prevents deletion.

### Inspection

- `WR-FR-008` Overview, Logs, Stats and Inspect shall retain their context during updates. Environment values shall remain hidden until explicitly revealed and selection changes shall clear reveal state.
- `WR-AC-008` Scroll within each tab and receive new samples. The active tab and viewport survive. Switching replicas suppresses old responses and resets environment visibility.

### Logs

- `WR-FR-009` A searchable, bounded viewer shall distinguish historical, following, ended and incomplete output. Each visible project record shall identify its source. Unavailable sources and dropped records shall be disclosed.
- `WR-AC-009` Filter a project with two replicas by service and text. Disconnect one source and overflow the buffer. Other output continues, losses are identified and leaving the view stops observation.

### Metrics

- `WR-FR-010` Only the selected running container shall supply CPU, memory, network and block histories. Rates shall reflect elapsed time. Missing intervals shall be gaps. Numeric values shall be readable without charts.
- `WR-AC-010` A 2048-byte change in two seconds shows 1024 B/s. A reset shows a gap. A 200% CPU sample remains visible. Changing containers clears prior history.

### Networks

- `WR-FR-011` Network search and details shall expose available identity, flags, addressing and verified attachments without management controls.
- `WR-AC-011` Select two same-name networks with distinct IDs. Only the selected network's verified attachments open details. Missing addresses and multiple subnets render without invented values.

### Settings

- `WR-FR-012` Settings shall identify the effective local connection, offer independent testing, explicit save and reset, and persist auto-connect and appearance choices. High contrast takes precedence.
- `WR-AC-012` Fail a test and cancel a theme preview. The current connection and theme remain unchanged. Save a valid local choice, restart and verify preferences. Remote schemes are rejected.

### Project details

- `WR-FR-013` Project names shall open services while disclosure controls toggle expansion. Networks and volumes shall show verified relationships independently from deletion ownership.
- `WR-AC-013` Open a project sharing an external network and volume with another. Both resources are visible, neither becomes a deletion target, and Back from a service restores project context.

### Overview

- `WR-FR-014` Overview shall link inventory counts, distinct services, running totals and project actions to their sources. Session events and measured usage shall identify absent or stale information.
- `WR-AC-014` Compare cards with inventory during a failed category refresh. Verify known counts, unavailable measurements, shared-layer accounting and separation of events across Engines.

### Global search

- `WR-FR-015` Ctrl K shall search current local resources by name, service, tag and identity without changing page filters or executing mutations.
- `WR-AC-015` Search two similar names. Open one result, remove the other externally and repeat. No result redirects to a different target and Escape restores focus.

### Convergence

- `WR-FR-016` The workspace shall support keyboard operation, narrow layouts, theme changes and bounded live updates while preserving synchronization and recovery behavior.
- `WR-AC-016` Exercise the page matrix with keyboard only and enlarged text. Interrupt the Engine during observation, reconnect and verify fresh data, restored controls and no orphan observers.

## Core checkpoint boundaries through WR-T035

Keep Containers as the initial page. Use the existing application name. Unavailable
features have no inactive menu placeholders. Only the existing lifecycle and removal
operations are allowed, with the exact scopes defined in features 002 through 006.
No file access through volume paths, remote profiles, creation, registry, build,
exec, restart, bulk operations, global prune or list-wide observation is included.
The [interaction contract](contracts/workspace.md) defines the interaction and recovery rules.
