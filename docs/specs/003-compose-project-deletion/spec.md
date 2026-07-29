# Feature Specification 003: Compose Project Deletion

Status: Implemented; acceptance evidence in progress
Roadmap: [R3](../../product/roadmap.md)  
Product requirements: PR-006, PR-011

## Intent

Let a user delete an existing Compose project with the default resource scope
of `docker compose down`, even though the GUI does not read or execute the
Compose file.

## User story

### PD-US-001 — Delete a project safely (P1)

As a user, I can review and confirm the exact containers and Compose-created
networks, then delete the project while preserving its data volumes, images,
external networks, and unrelated resources.

## Functional requirements

- `PD-FR-001`: Project deletion shall begin from a fresh authoritative
  container and network inventory.
- `PD-FR-002`: The system shall select containers whose exact non-empty
  `com.docker.compose.project` label equals the project key.
- `PD-FR-003`: The system shall select networks whose exact non-empty
  `com.docker.compose.project` label equals the project key.
- `PD-FR-004`: Network attachment alone shall never make an external or
  unlabelled network eligible.
- `PD-FR-005`: Before mutation, the system shall show every selected container
  and network and state which resource types will be preserved.
- `PD-FR-006`: Confirmation shall create an immutable deletion plan containing
  exact container and network IDs.
- `PD-FR-007`: The system shall gracefully stop every active confirmed
  container before removing any container.
- `PD-FR-008`: If any stop fails, the system shall abort before container
  removal and show all stop results.
- `PD-FR-009`: The system shall revalidate project membership after stopping
  and abort for new unconfirmed project containers.
- `PD-FR-010`: The system shall remove confirmed containers without force and
  without removing their volumes.
- `PD-FR-011`: The system shall not remove networks if any project container
  removal fails or an authoritative refresh finds a remaining project
  container.
- `PD-FR-012`: After all project containers are absent, the system shall remove
  confirmed project networks without force.
- `PD-FR-013`: The system shall preserve named and anonymous volumes, images,
  external networks, unlabelled networks, and unrelated networks.
- `PD-FR-014`: Results shall identify phase and outcome for every target.
- `PD-FR-015`: Failed confirmed network removals shall remain available for
  exact-ID retry even after the container-derived project row disappears.
- `PD-FR-016`: Newly discovered resources shall never be added to an in-flight
  destructive plan without new confirmation.

## Non-functional requirements

- `PD-NFR-001`: Only one deletion may operate on a project at a time.
- `PD-NFR-002`: Cancellation before a daemon request prevents that request;
  cancellation after acceptance does not claim rollback.
- `PD-NFR-003`: The operation shall remain recoverable after daemon
  interruption by refreshing and reporting observed state.
- `PD-NFR-004`: Exact target IDs and phase outcomes shall be available to safe
  diagnostics without including container configuration or logs.

## Acceptance scenarios

### PD-AC-001 — Running project deletion

Given a running project with two containers and one project-labelled network,
when the user confirms deletion, then both containers stop and are removed
before the network is removed.

### PD-AC-002 — Preserved named volume and image

Given a project uses a named volume and local image, when deletion completes,
then its containers and project networks are absent while the volume and image
remain.

### PD-AC-003 — Preserved external network

Given a project container attaches to an unlabelled external network, when
deletion completes, then the external network remains.

### PD-AC-004 — Stop failure

Given one project container cannot be stopped, when deletion runs, then no
project container or network is removed and all stop outcomes are shown.

### PD-AC-005 — Container removal partial failure

Given all containers stop but one removal fails, when deletion continues, then
successful and failed removals are shown and no project network is removed.

### PD-AC-006 — Membership drift

Given a new project-labelled container appears after confirmation, when
membership is revalidated, then deletion aborts before removing containers and
requires a new confirmation.

### PD-AC-007 — Network conflict and retry

Given containers are removed but a confirmed project network has another active
endpoint, when network removal fails, then the failure remains visible and an
exact retry becomes available without broad network discovery.

## Edge cases

- Project has no active containers.
- Project has no project-labelled network.
- Confirmed target disappears externally and returns not found.
- Daemon disconnects between phases.
- Network ID is gone by retry time.
- Another project uses a different network with a similar name.
- Project row disappears after containers are removed but cleanup result remains.

## Exclusions

- Compose file parsing or CLI execution.
- Volume or image deletion options.
- Force removal.
- Removing newly discovered or unconfirmed resources.
- General network-management UI.
