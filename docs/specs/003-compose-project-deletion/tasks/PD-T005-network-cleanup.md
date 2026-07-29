---
id: PD-T005
feature: 003-compose-project-deletion
requirements: [PD-FR-003, PD-FR-004, PD-FR-011, PD-FR-012, PD-FR-013]
acceptance: [PD-AC-001, PD-AC-002, PD-AC-003, PD-AC-007]
depends_on: [PD-T004]
parallel: false
status: implemented; real Compose network fixture pending
---

# Implement confirmed project-network cleanup

## Outcome

Only confirmed exact-ID networks still carrying the matching project label are
removed, and only after authoritative proof that project containers are absent.

## Expected changes

- Extend gateway with inspect and exact network removal.
- Recheck network ID and project label before mutation.
- Preserve external, unlabelled, differently labelled, and unconfirmed networks.
- Record already absent and conflict outcomes.

## Verification

Use real Compose project/default networks, external attachment, unrelated
network, active foreign endpoint, and label-mismatch fixtures.

## Done when

Project networks are removed with default-down scope and all preserved-resource
assertions pass.
