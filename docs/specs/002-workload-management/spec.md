# Feature Specification 002: Workload Management

Status: Prior presentation implemented. Workspace changes tracked in [008](../008-workspace-redesign/tasks/README.md).
Roadmap: [R2](../../product/roadmap.md)  
Product requirements: PR-002, PR-003, PR-004, PR-005, PR-011

## Intent

Turn the raw container inventory into a Docker Desktop-style workload view.
Compose-managed containers appear under project groups; standalone containers
remain visible. Users can start, stop, and safely remove existing containers
without creating new resources.

## User stories

### WM-US-001 — Understand workloads (P1)

As a user, I can see each container once in its project or the Standalone
section and switch to a flat list without losing identity.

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
- `WM-FR-004`: Each matching container shall occupy exactly one position in either mode.
- `WM-FR-005`: Scaled replicas and one-off Compose containers shall remain
  separate rows, including inside the project in grouped mode.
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
- `WM-FR-015`: Grouped mode shall default to one expandable row per project
  followed by a distinct Standalone section with no project operations.
  Omit empty sections. Flat mode shall list containers without parent rows.
  Combine status and text filters without changing membership or action scope.
- `WM-FR-016`: Project disclosure shall toggle expansion. The project name
  shall open Services. Display full counts and state and expose eligible
  start, stop and confirmed project deletion even when collapsed.
- `WM-FR-017`: Align Name, Status (including health), Image, Ports and Actions
  in both modes. Keep the primary lifecycle action inline and secondary actions
  in an accessible menu. Container names open inspection with accessible full
  identity. Keep short and full IDs searchable without a dedicated column.
- `WM-FR-018`: Destructive confirmation shall use a focused dialog rather than
  displacing the workload list, and operation results shall remain visible
  without reserving an empty result row.
- `WM-FR-019`: Search shall retain a matching project or the parent of a
  matching child and may temporarily reveal search matches without replacing
  the user's remembered expansion preference.
- `WM-FR-020`: Sort projects by case-insensitive name then exact label.
  Retain service, display-name and full-ID ordering for project children.
  Sort flat and standalone rows by case-insensitive display name then full ID.

## Non-functional requirements

- `WM-NFR-001`: Group operations shall use bounded concurrency.
- `WM-NFR-002`: Gateway calls shall always use full container IDs.
- `WM-NFR-003`: Rows and actions shall expose accessible names and keyboard
  navigation.
- `WM-NFR-004`: Classification and action eligibility shall be deterministic
  pure domain behavior.
- `WM-NFR-005`: Name and action controls shall remain usable at the minimum
  supported window width; lower-priority columns shall hide before horizontal
  truncation makes those controls unusable.
- `WM-NFR-006`: Inventory refresh shall reconcile stable rows rather than
  rebuilding the complete interactive widget tree, preserving valid expansion,
  focus, selection, and visible position.

## Acceptance scenarios

### WM-AC-001 — Compose and standalone classification

Given two containers under `shop`, one under `metrics` and one unlabelled,
expanding both projects shows three project children and one Standalone
member. Switching to flat mode shows the same four IDs once each. A real
project named Standalone remains distinct from the final section.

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

### WM-AC-008 — Columnar hierarchy

Given mixed workloads, grouped mode orders projects before Standalone.
Toggle disclosure, apply a status filter, switch to flat mode and clear the
filter. All matching rows align under Name, Status, Image, Ports and Actions.
Returning to grouped mode preserves expansion and project child order.
Activating a container opens its inspection.

### WM-AC-009 — Project-row actions

Given a collapsed mixed project with a filtered-out member, start and stop
still target their respective eligible members of the complete project.
Delete opens the existing exact-scope confirmation. Neither menu nor action
triggers navigation or disclosure. The chevron toggles expansion and the
project name opens Services with Back restoring the list.

### WM-AC-010 — Responsive accessible operation

Given light or dark theme and the minimum supported window width, when a user
navigates by keyboard or assistive technology, then each row's hierarchy,
state, name, and available actions remain identifiable and operable while
lower-priority data remains available through inspection.

## Edge cases

- Project names differ only by case.
- Duplicate or empty display names.
- Unknown future container state.
- Container disappears during an action.
- Project membership changes during a group start or stop.
- All group targets are already in the requested state.
- Long project, service, container, image, status, and port values.
- A matching child in an otherwise collapsed project during active search.
- The focused row or action disappears during an authoritative refresh.

## Exclusions from this slice

- Creating or recreating a container.
- Compose dependency ordering or health waiting.
- Project deletion; owned by feature 003.
- Pause, resume, restart, rename, or update operations in this slice.
- List-wide statistics streams. WX-FR-036 permits bounded one-shot CPU and
  memory reads for visible running rows only.
- Last-started inspection fan-out, inventory charts, or unsupported Docker Desktop services.
- Bulk removal. WX-FR-037 permits reviewed start and stop for checked,
  visible, eligible containers only.
- Workspace search belongs to WR-FR-015 and selected-container charts to
  WR-FR-010. Neither adds a list-wide observation stream.

## Release integration

WX-FR-036–038 own visible-row samples, selected lifecycle operations and restart. WX-FR-044–046 cover creation. See the [extension requirements](../008-workspace-redesign/extensions.md).
