---
id: VM-T002
feature: 006-volume-management
requirements: [VM-FR-002, VM-FR-003, VM-FR-004]
acceptance: [VM-AC-001, VM-AC-002]
depends_on: [VM-T001]
parallel: false
status: planned
---

# Project container attachments onto named volumes

## Outcome

Volume rows list every running/stopped container destination, exclude bind
mounts, and derive conservative removal eligibility.

## Expected changes

- Join exact named-volume mount sources to volume names.
- Include read-only destinations and stopped containers.
- Require fresh volume/container categories for removal eligibility.

## Verification

Projection matrix covering stopped/running, bind, tmpfs, missing volume, and
stale categories.

## Done when

VM-AC-001 and VM-AC-002 pass.

