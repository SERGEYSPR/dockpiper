# Feature Specification 007: Hardening and Release

Status: Draft  
Roadmap: [R7](../../product/roadmap.md)  
Product requirements: PR-010, PR-011 and product-level acceptance PA-001–PA-006

## Intent

Converge completed features into an accessible, diagnosable, resilient, and
installable Linux release without adding new resource-management capabilities.

## User stories

- `HR-US-001` (P1): As a user, failures explain what happened and how to recover
  without exposing secrets.
- `HR-US-002` (P1): As a user, I can install and launch the application from my
  desktop environment.
- `HR-US-003` (P2): As a maintainer, I can reproduce integration and release
  verification without risking unrelated Docker resources.

## Functional requirements

- `HR-FR-001`: Object-specific failures shall appear with their resource and
  operation; batch failures shall retain per-target outcomes.
- `HR-FR-002`: Last known data shall remain visible but stale during
  disconnection and mutation controls shall be disabled.
- `HR-FR-003`: Diagnostics shall include application/build, Linux session,
  redacted endpoint, Engine/API versions, recent normalized errors, inventory
  freshness/counts, and project-deletion phase outcomes.
- `HR-FR-004`: Diagnostics shall exclude credentials, environment values,
  container logs, keys, raw inspect payloads, and arbitrary Docker CLI config.
- `HR-FR-005`: Debian and RPM packages shall install the executable, desktop
  entry, icons, metadata, and required settings artifacts.
- `HR-FR-006`: Packages shall not install Docker Engine, Compose, or a VM.
- `HR-FR-007`: Installation documentation shall cover rootful/rootless
  discovery and permission troubleshooting without automatic host mutation.
- `HR-FR-008`: Integration tests shall create and delete only uniquely
  identified fixture resources and shall never call global prune.
- `HR-FR-009`: The release shall document exact features, exclusions, Compose
  grouping, and project-deletion preservation semantics.
- `HR-FR-010`: All primary navigation, rows, actions, dialogs, and status
  changes shall be keyboard accessible and expose meaningful accessible names.

## Non-functional requirements

- `HR-NFR-001`: Long-running event/log/stats use shall have bounded memory and
  no orphan background tasks.
- `HR-NFR-002`: Representative inventory size, hardware, timing, and memory
  results shall be recorded before setting release performance claims.
- `HR-NFR-003`: Format, clippy with warnings denied, unit, adapter, integration,
  and GUI smoke checks shall pass.
- `HR-NFR-004`: Packaged license notices shall satisfy dependency obligations.

## Acceptance scenarios

- `HR-AC-001`: Permission denied produces safe guidance and no elevation.
- `HR-AC-002`: Daemon interruption preserves stale inventory and later recovers.
- `HR-AC-003`: Diagnostic export contains useful versions and errors but none
  of the excluded sensitive material.
- `HR-AC-004`: Debian and RPM installation produces a launchable desktop entry
  without installing Docker or Compose.
- `HR-AC-005`: The integration suite leaves unrelated pre-existing Docker
  resources unchanged.
- `HR-AC-006`: Keyboard-only navigation can reach every first-release action.
- `HR-AC-007`: Product-level acceptance PA-001 through PA-006 passes and every
  feature requirement has task and verification evidence.

## Exclusions from this slice

- Flatpak and AppImage in the first release.
- Telemetry and remote diagnostic upload.
- Automatic Docker installation or permission changes.
- New product management features.

## Release integration

Include PA-007 at final convergence without adding management code in this slice. See the [extension requirements](../008-workspace-redesign/extensions.md).
