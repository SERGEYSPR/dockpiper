---
id: PD-T002
feature: 003-compose-project-deletion
requirements: [PD-FR-005, PD-FR-006, PD-FR-013]
acceptance: [PD-AC-001, PD-AC-002, PD-AC-003]
depends_on: [PD-T001]
parallel: false
status: implemented; graphical-session smoke pending
---

# Implement exact project-deletion confirmation

## Outcome

`Delete project` presents every confirmed container and network and clearly
states that volumes, images, external, unlabelled, and unrelated networks remain.

## Expected changes

- Add project action and confirmation component.
- Show active/stopped counts and exact target names/short IDs.
- Block confirmation when inventory is stale or targets are transitioning.
- Freeze the immutable plan only after explicit confirmation.

## Verification

Component tests assert exact target lists, preserved-resource wording,
cancellation, and stale-state disabling.

## Done when

No destructive request occurs before a confirmed immutable plan exists.
