---
id: IM-T002
feature: 005-image-management
requirements: [IM-FR-003, IM-FR-004, IM-FR-007]
acceptance: [IM-AC-003]
depends_on: [IM-T001]
parallel: false
status: planned
---

# Project container usage onto images

## Outcome

Every image view lists referencing running and stopped containers and exposes
conservative removal eligibility from fresh inventory.

## Expected changes

- Match authoritative image IDs and available references.
- Include stopped containers.
- Explain usage without treating local projection as daemon authority.

## Verification

Projection tests for ID, tagged, untagged, stopped, externally removed, and
stale inventory cases.

## Done when

IM-AC-003 passes and image identity never collapses into tag identity.

