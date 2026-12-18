# Feature Specification 001: Engine Inventory

Status: Implemented; acceptance evidence in progress  
Roadmap: [R1](../../product/roadmap.md)  
Product requirements: PR-001, PR-002, PR-010, PR-011

## Intent

Launch a native desktop shell, connect to an existing local Docker Engine, and
maintain an accurate inventory of containers, images, volumes, and networks.
This slice is read-only and establishes the foundation for later features.

## User stories

### EI-US-001 — Connect to the local Engine (P1)

As a Linux user, I can launch the application and understand whether it is
connected to my Docker Engine without running the GUI as root.

### EI-US-002 — See existing resources (P1)

As a user, I can see all running and stopped containers and the available
images and named volumes after connection.

### EI-US-003 — Observe external changes (P1)

As a user, I see resources change when Docker is modified outside the GUI.

### EI-US-004 — Recover from daemon interruption (P2)

As a user, I retain the last known inventory while Docker restarts and the GUI
reconnects automatically.

## Functional requirements

- `EI-FR-001`: The system shall start and show a usable shell without requiring
  a running Docker daemon.
- `EI-FR-002`: The system shall resolve a configured Unix endpoint, a Unix
  `DOCKER_HOST`, the rootless runtime socket, and `/var/run/docker.sock` in that
  precedence order.
- `EI-FR-003`: The system shall reject unsupported SSH, TCP, and TLS endpoints
  without silently selecting another daemon.
- `EI-FR-004`: The system shall distinguish missing socket, permission denied,
  daemon unavailable, incompatible API, connected, and reconnecting states.
- `EI-FR-005`: The system shall negotiate a compatible Engine API version and
  expose Engine version information for diagnostics.
- `EI-FR-006`: The system shall request all containers, including stopped
  containers.
- `EI-FR-007`: The system shall inventory images, named volumes, and networks.
- `EI-FR-008`: The system shall publish normalized application-owned snapshots
  instead of exposing Docker-library models to UI components.
- `EI-FR-009`: The system shall subscribe to Docker events after its initial
  snapshot and refresh affected categories.
- `EI-FR-010`: The system shall coalesce event bursts and prevent concurrent
  duplicate refreshes for one category.
- `EI-FR-011`: The system shall retain successful category data when another
  category fails and shall mark failed data stale.
- `EI-FR-012`: The system shall reconnect with bounded backoff after stream or
  daemon interruption and perform a full refresh after reconnection.
- `EI-FR-013`: The system shall provide a manual refresh action that does not
  create duplicate work.
- `EI-FR-014`: The system shall cancel refresh, event, and reconnect work on
  endpoint change or application shutdown.

## Non-functional requirements

- `EI-NFR-001`: No Docker or filesystem request may block the GTK main thread.
- `EI-NFR-002`: Finite Engine operations shall have timeouts; long-lived streams
  shall have explicit cancellation instead.
- `EI-NFR-003`: Full Engine IDs remain internal even when shortened for display.
- `EI-NFR-004`: Credentials and sensitive endpoint material shall not enter
  diagnostic logs.

## Acceptance scenarios

### EI-AC-001 — Disconnected launch

Given no Docker socket is available, when the application starts, then the
shell opens and displays a missing-daemon state without terminating.

### EI-AC-002 — Complete container inventory

Given one running and one stopped container, when the initial snapshot
completes, then both containers appear exactly once.

### EI-AC-003 — Rootless endpoint

Given a reachable rootless socket and no explicit endpoint, when connection
resolution runs, then the rootless Engine is selected without elevation.

### EI-AC-004 — Unsupported endpoint

Given `DOCKER_HOST` selects an SSH or TCP endpoint, when connection resolution
runs, then the app reports that the endpoint is unsupported and does not use
the default socket.

### EI-AC-005 — External event

Given a connected application, when an external Docker command creates or
removes a test resource, then the affected inventory updates without manual
refresh.

### EI-AC-006 — Daemon restart

Given a populated snapshot, when the daemon becomes unavailable and later
returns, then the old snapshot is marked stale, mutations remain unavailable,
and a refreshed snapshot appears after reconnection.

### EI-AC-007 — Partial category failure

Given containers load successfully but volume inventory fails, when refresh
finishes, then containers remain visible and volumes are marked stale or
unavailable.

### EI-AC-008 — Permission denied

Given an existing socket the user cannot access, when the app connects, then it
shows permission guidance and never invokes privilege escalation.

## Edge cases

- An event arrives between initial snapshot requests and event subscription.
- A resource disappears before a follow-up inspect.
- The daemon returns an unknown future container state.
- The selected endpoint changes while a refresh is in flight.
- Event stream reconnects but the daemon generation has changed.
- One inventory category is empty.

## Exclusions from this slice

- All resource mutations.
- Remote Docker endpoints.
- Docker context modification.
- Compose grouping and lifecycle presentation.

## Release integration

WX-FR-053 handles explicit SSH profiles separately. Local discovery still rejects remote URLs. See the [extension requirements](../008-workspace-redesign/extensions.md).
