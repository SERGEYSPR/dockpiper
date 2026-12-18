# Product Specification: Native Docker Client

Status: Draft  
Version: 1.1

## Product intent

Provide a lightweight Linux desktop application for viewing and managing an
already-installed native Docker Engine without the virtual machine, bundled
daemon, and broad feature set of Docker Desktop.

## Target user

A Linux developer or operator who:

- already runs Docker Engine locally;
- wants a graphical overview of existing workloads and resources;
- uses Docker Compose and expects its containers to appear as one application;
- wants safe lifecycle operations without memorizing routine CLI commands;
- does not want Docker Desktop to introduce a VM or replace the native daemon.

## Product outcomes

- Existing Docker resources become understandable at a glance.
- Compose-created containers appear as coherent project groups.
- Routine start, stop, inspection, and safe deletion actions are available.
- Project deletion behaves like default `docker compose down` for containers
  and Compose-created networks.
- The user remains in control of destructive scope.
- The application remains useful through daemon restarts and partial failures.

## Product requirements

- `PR-001`: The product shall use an existing native Docker Engine and shall
  not install or manage a VM.
- `PR-002`: The product shall display running and stopped containers.
- `PR-003`: The product shall group Compose-managed containers by their
  canonical Compose project metadata.
- `PR-004`: The product shall start and stop existing individual containers
  and existing project groups.
- `PR-005`: The product shall remove stopped individual containers safely.
- `PR-006`: The product shall delete a Compose project with default
  down-equivalent container and network scope.
- `PR-007`: The product shall display container configuration, health, logs,
  and runtime statistics.
- `PR-008`: The product shall list, inspect, and safely remove local images.
- `PR-009`: The product shall list, inspect, and safely remove unused named
  volumes.
- `PR-010`: The product shall remain synchronized with changes made outside the
  GUI.
- `PR-011`: The product shall explain connection, permission, conflict, and
  partial-operation failures without claiming false success.

- `PR-012` The GTK workspace shall cover WR-FR-001 through WR-FR-016
  and WX-FR-036 through WX-FR-055 in the same release. Explicitly selected
  SSH profiles are distinct from local endpoint discovery.

## Product constraints

- `PC-001`: Linux desktop is the only first-release target.
- `PC-002`: The GUI runs without elevated privileges.
- `PC-003`: The Docker and Compose CLIs are not runtime dependencies.
- `PC-004`: Product code communicates with Docker through the Engine API.
- `PC-005`: No destructive operation uses force in the first release.
- `PC-006`: Project deletion preserves volumes and images.
- `PC-007`: Unsupported remote endpoint schemes do not silently fall back to a
  different daemon.

## First-release exclusions

- Modifying existing container configuration or executing Compose files.
- Global prune, forced or bulk removal, arbitrary host filesystem browsing,
  editing container files, automatic registry publication and volume restore.
- Swarm, Kubernetes, Podman, and containerd management.
- VM and Docker Engine installation.
- Direct TCP/TLS Engine URLs or implicit remote endpoint selection.

## Product-level acceptance

- `PA-001`: With a local Engine containing standalone and Compose containers,
  every running and stopped container is visible exactly once.
- `PA-002`: Starting, stopping, and deleting supported resources through the
  GUI produces the same authoritative state visible through the Docker Engine.
- `PA-003`: Deleting a Compose project removes its containers and
  Compose-created networks while preserving named volumes, images, external
  networks, and unrelated resources.
- `PA-004`: Restarting the Docker daemon does not require restarting the GUI.
- `PA-005`: A user without socket permission receives a safe diagnostic and the
  GUI does not attempt privilege escalation.
- `PA-006`: Debian and RPM packages install a working desktop entry, icon, and
  executable without installing Docker or a VM.

- `PA-007` Core acceptance at WR-T035 and extension acceptance through
  WR-T055 pass with separate evidence for synthetic and live operations.

## Feature ownership

Detailed requirements and acceptance scenarios live in the roadmap-linked
feature specifications. Product requirements remain stable anchors and are
referenced by those features.

