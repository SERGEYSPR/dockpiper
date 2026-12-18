# Feature Specification 004: Container Inspection

Status: Implemented; real-Engine acceptance evidence in progress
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
  container. Independent non-streaming reads for visible running rows follow
  [WX-FR-036](../008-workspace-redesign/contracts/extensions.md).
- `CI-FR-009`: Missing stats fields shall display unavailable rather than a
  fabricated zero.
- `CI-FR-010`: Selection change, disconnect, view closure, or shutdown shall
  cancel obsolete inspect, log, and stats work.
- `CI-FR-011`: Data from a prior selection generation shall never appear under
  a newly selected container.
- `CI-FR-012`: Diagnostic export shall exclude environment values, raw inspect
  JSON, and log content by default.
- `CI-FR-013`: Incoming detail, log, and statistics updates shall preserve the
  active inspection tab and the user's scroll position within Overview, Logs,
  Stats, and Inspect; selecting a different container may reset the viewport.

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
- `CI-AC-008`: Given a user has scrolled within any inspection tab, when live
  statistics or logs update, then changed values appear in place without
  replacing the tab widgets, changing the active tab, or returning its
  viewport to the top.

## Exclusions from this slice

- Exec, terminal, debug toolbox, and process control.
- Container filesystem editing. Read-only browsing is covered by
  [WX-FR-055](../008-workspace-redesign/contracts/extensions.md#container-files-wx-fr-055).
- Container configuration mutation.
- Log persistence or export in this slice.

## Workspace integration

CI-FR-008 and CI-FR-009 also apply to [WR-FR-010](../008-workspace-redesign/spec.md)
chart history. Only the selected running container supplies chart history.
WR-FR-009 owns the separate project log view and source coverage. The header
delegates existing lifecycle actions to feature 002. Inspection stays read-only.

## Release integration

WX-FR-036 owns bounded inventory sampling separately from selected live inspection. WX-FR-039, 054 and 055 own explicit exports, terminal sessions and file viewing. See the [extension requirements](../008-workspace-redesign/extensions.md).
