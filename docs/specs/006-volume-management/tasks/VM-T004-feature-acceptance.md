---
id: VM-T004
feature: 006-volume-management
requirements: [VM-FR-001, VM-FR-002, VM-FR-003, VM-FR-004, VM-FR-005, VM-FR-006, VM-FR-007, VM-FR-008]
acceptance: [VM-AC-001, VM-AC-002, VM-AC-003, VM-AC-004, VM-AC-005]
depends_on: [VM-T003, PD-T007]
parallel: false
status: in-progress
---

# Verify feature 006 and volume preservation

## Outcome

Volume management and the cross-feature project-deletion preservation rule are
validated against exact pre/post Engine inventories.

## Verification

Run all VM scenarios, including VM-AC-005 after PD acceptance, quality checks,
and convergence.

## Done when

Every VM requirement has evidence and roadmap R6 can be marked done.
