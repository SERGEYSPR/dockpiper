---
id: EI-T003
feature: 001-engine-inventory
requirements: [EI-FR-002, EI-FR-003, EI-FR-004, EI-FR-005]
acceptance: [EI-AC-003, EI-AC-004, EI-AC-008]
depends_on: [EI-T002]
parallel: false
status: in-progress
---

# Implement endpoint resolution and Engine connection

## Outcome

The application deterministically selects supported local Unix sockets,
negotiates Engine compatibility, and reports typed connection failures.

## Expected changes

- Implement configured, environment, rootless, and system socket precedence.
- Reject non-Unix schemes without fallback.
- Validate socket type, ping the daemon, and record Engine/API versions.
- Convert missing, permission, unavailable, and incompatible failures.

## Verification

- Isolated environment and fake socket resolver tests.
- Mock gateway connection/error tests.
- Rootless and permission-denied manual/integration checks where available.

## Done when

EI-AC-003, EI-AC-004, and EI-AC-008 pass without host permission mutation.

## Evidence

- Unit tests cover configured/environment/rootless precedence and rejecting
  unsupported `DOCKER_HOST` values without fallback.
- The Bollard adapter negotiates API version and maps missing sockets,
  permissions, timeouts, and daemon errors to typed safe errors.
- Rootless and permission-denied acceptance runs remain pending on a suitable
  host; the application does not alter permissions or request elevation.
