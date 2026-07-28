# Feature Specification 002: Workload Management

Status: Implemented; acceptance evidence in progress
Roadmap: [R2](../../product/roadmap.md)  
Product requirements: PR-002, PR-003, PR-004, PR-005, PR-011

## Intent

Turn the raw container inventory into a Docker Desktop-style workload view.
Compose-managed containers appear under project groups; standalone containers
remain visible. Users can start, stop, and safely remove existing containers
without creating new resources.

## User stories

### WM-US-001 — Understand workloads (P1)

As a user, I see every container exactly once under either its Compose project
or the Standalone section.

### WM-US-002 — Manage one container (P1)

As a user, I can start or stop an eligible existing container and remove a
non-running container after confirmation.

### WM-US-003 — Start or stop a project group (P1)

As a user, I can start stopped members or stop active members of an existing
Compose project and understand partial failures.

### WM-US-004 — Find a workload (P2)

As a user, I can search by project, service, container, image, or ID without
losing my selection and expansion state on refresh.

## Functional requirements

- `WM-FR-001`: The system shall classify a container under the exact non-empty
  `com.docker.compose.project` label value.
- `WM-FR-002`: The system shall classify a container with no non-empty project
  label as standalone.
- `WM-FR-003`: The system shall display
  `com.docker.compose.service` for Compose containers and `Unknown service` when
  that value is unavailable.
- `WM-FR-004`: Every container shall appear exactly once.
- `WM-FR-005`: Scaled replicas and one-off Compose containers shall remain
  separate container rows in the project group.
- `WM-FR-006`: The system shall derive project counts, health summary, and
  `Running`, `Stopped`, `Mixed`, `Transitioning`, or `Unavailable` state.
- `WM-FR-007`: The system shall expose start only for existing startable
  containers and stop only for supported active states.
- `WM-FR-008`: Individual removal shall require confirmation and shall be
  available only for a non-running, non-transitioning container.
- `WM-FR-009`: Project start shall target only existing startable members;
  project stop shall target only applicable active members.
- `WM-FR-010`: Group actions shall return and display one result per targeted
  container and shall not summarize partial failure as success.
- `WM-FR-011`: The system shall refresh authoritative state after every
  lifecycle action.
- `WM-FR-012`: The system shall search project, service, container name, image
  reference, full ID, and short ID.
- `WM-FR-013`: Refresh shall preserve expansion, selection, and scroll position
  when the identified items still exist.
- `WM-FR-014`: Action controls shall be disabled while their target is already
  transitioning or has an operation in flight.

## Non-functional requirements

- `WM-NFR-001`: Group operations shall use bounded concurrency.
- `WM-NFR-002`: Gateway calls shall always use full container IDs.
- `WM-NFR-003`: Rows and actions shall expose accessible names and keyboard
  navigation.
- `WM-NFR-004`: Classification and action eligibility shall be deterministic
  pure domain behavior.

## Acceptance scenarios

### WM-AC-001 — Compose and standalone classification

Given two containers with project `shop`, one with project `metrics`, and one
without a project label, when workloads render, then the containers appear
exactly once under `shop`, `metrics`, and Standalone respectively.

### WM-AC-002 — Missing service label

Given a container with a project label and no service label, when the group
renders, then it stays in the project and displays `Unknown service`.

### WM-AC-003 — Stopped-only project

Given all containers in a project are stopped, when inventory loads, then the
project remains visible with state `Stopped`.

### WM-AC-004 — Individual lifecycle

Given an exited container, when the user starts it, then the start control is
disabled in flight and the row becomes running after authoritative refresh.

### WM-AC-005 — Safe individual removal

Given a running container, then remove is unavailable; given the same container
stopped, when removal is confirmed, then only that exact container is removed.

### WM-AC-006 — Partial group start

Given two stopped project containers and one start fails, when project start
completes, then each target result is shown and the project reports completion
with errors.

### WM-AC-007 — Search and refresh continuity

Given an expanded selected project and an active search, when an unrelated
Docker event refreshes inventory, then matching rows, expansion, selection, and
scroll remain stable.

## Edge cases

- Project names differ only by case.
- Duplicate or empty display names.
- Unknown future container state.
- Container disappears during an action.
- Project membership changes during a group start or stop.
- All group targets are already in the requested state.

## Exclusions

- Creating or recreating a container.
- Compose dependency ordering or health waiting.
- Project deletion; owned by feature 003.
- Pause, resume, restart, rename, or update operations in the first release.
