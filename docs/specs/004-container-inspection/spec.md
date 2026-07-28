# Feature Specification 004: Container Inspection

Status: Draft  
Roadmap: [R4](../../product/roadmap.md)  
Product requirements: PR-007, PR-011

## Intent

Provide read-only configuration, health, log, and runtime-statistics visibility
for a selected existing container without adding exec or filesystem editing.

## User stories

### CI-US-001 — Inspect configuration (P1)

As a user, I can understand how a selected container is configured and connected.

### CI-US-002 — Read logs (P1)

As a user, I can read historical logs and follow new output with bounded memory.

### CI-US-003 — Observe resource usage (P2)

As a user, I can see CPU, memory, network, and block-I/O statistics for the
selected running container.

## Functional requirements

- `CI-FR-001`: The system shall load details only for the currently selected
  container and shall not block the UI.
- `CI-FR-002`: Details shall include identity, timestamps, state, health, image,
  command, entry point, working directory, user, restart policy, ports, mounts,
  networks, labels, and available exit information.
- `CI-FR-003`: Environment values shall be hidden until explicitly revealed.
- `CI-FR-004`: Raw inspect JSON shall be searchable and copyable.
- `CI-FR-005`: The system shall display historical logs for running or stopped
  containers and optionally follow active output.
- `CI-FR-006`: Log display shall preserve stdout/stderr distinction when the
  Engine stream provides it.
- `CI-FR-007`: The log buffer shall be bounded and shall disclose when old
  entries are discarded.
- `CI-FR-008`: The system shall stream stats only for the selected running
  container.
- `CI-FR-009`: Missing stats fields shall display unavailable rather than a
  fabricated zero.
- `CI-FR-010`: Selection change, disconnect, view closure, or shutdown shall
  cancel obsolete inspect, log, and stats work.
- `CI-FR-011`: Data from a prior selection generation shall never appear under
  a newly selected container.
- `CI-FR-012`: Diagnostic export shall exclude environment values, raw inspect
  JSON, and log content by default.

## Non-functional requirements

- `CI-NFR-001`: Log and stats streams shall have bounded application memory.
- `CI-NFR-002`: UI stats updates shall be throttled independently of stream
  arrival.
- `CI-NFR-003`: Sensitive values shall not enter structured logs.

## Acceptance scenarios

- `CI-AC-001`: Selecting a container shows normalized details and its exact
  Compose labels, ports, mounts, and networks.
- `CI-AC-002`: A stopped container displays historical logs without starting a
  follow stream.
- `CI-AC-003`: A running container follows logs; leaving the view stops the
  stream.
- `CI-AC-004`: Exceeding the log buffer limit evicts oldest records and displays
  an eviction notice.
- `CI-AC-005`: Stats display CPU and memory for a running container and stop
  after selection changes.
- `CI-AC-006`: Rapidly selecting two containers never shows the first
  container's late data under the second.
- `CI-AC-007`: Exported diagnostics contain no revealed environment values,
  inspect payload, or logs.

## Exclusions

- Exec, terminal, debug toolbox, and process control.
- Container filesystem browsing or editing.
- Container configuration mutation.
- Log persistence or export in the first release.

