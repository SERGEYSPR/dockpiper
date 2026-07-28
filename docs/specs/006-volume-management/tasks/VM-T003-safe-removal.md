---
id: VM-T003
feature: 006-volume-management
requirements: [VM-FR-004, VM-FR-005, VM-FR-006, VM-FR-007]
acceptance: [VM-AC-003, VM-AC-004]
depends_on: [VM-T002]
parallel: false
status: planned
---

# Implement confirmed non-forced unused-volume removal

## Outcome

An unused exact named volume can be removed after a permanent-data warning,
while attachment races remain safe Engine conflicts.

## Expected changes

- Implement gateway contract and exact-name confirmation.
- Enforce no attachments and fresh inventory.
- Use non-forced removal and refresh containers/volumes afterward.
- Render conflict, not-found, timeout, and cancellation.

## Verification

Mock and real used/unused/race fixtures; assert no create, force, browse, or
prune operation exists.

## Done when

VM-AC-003 and VM-AC-004 pass.

