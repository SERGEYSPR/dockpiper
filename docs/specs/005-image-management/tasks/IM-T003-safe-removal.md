---
id: IM-T003
feature: 005-image-management
requirements: [IM-FR-005, IM-FR-006, IM-FR-007, IM-FR-008, IM-FR-009]
acceptance: [IM-AC-004, IM-AC-005]
depends_on: [IM-T002]
parallel: false
status: planned
---

# Implement confirmed non-forced image removal

## Outcome

An eligible exact image target can be confirmed and removed without force, with
accurate untag/delete records and conflict explanations.

## Expected changes

- Implement gateway contract and removal dialog.
- Disable removal for known references or stale inventory.
- Render each Engine response record.
- Refresh images and containers after terminal response.

## Verification

Mock untag/delete/conflict/not-found plus real unique-image fixture. Assert no
force, prune, or registry method is reachable.

## Done when

IM-AC-004 and IM-AC-005 pass.

