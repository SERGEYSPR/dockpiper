---
id: PD-T001
feature: 003-compose-project-deletion
requirements: [PD-FR-001, PD-FR-002, PD-FR-003, PD-FR-004, PD-FR-006, PD-FR-016]
acceptance: [PD-AC-002, PD-AC-003]
depends_on: [WM-T007]
parallel: false
status: implemented
---

# Implement network ownership and immutable deletion planning

## Outcome

A fresh inventory produces an immutable exact-ID plan containing only matching
project containers and matching project-labelled networks.

## Expected changes

- Implement project-network association by exact label.
- Implement immutable plan and target validation.
- Reject stale/incomplete inventory and unsupported generations.
- Explicitly exclude attachment-only and unlabelled networks.

## Verification

Table-test labelled/unlabelled/external networks, similar names, case variants,
and post-confirmation immutability.

## Done when

The plan cannot represent volumes/images or grow after confirmation.
