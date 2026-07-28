---
id: WM-T002
feature: 002-workload-management
requirements: [WM-FR-006, WM-FR-007, WM-FR-008, WM-FR-009, WM-FR-014]
acceptance: [WM-AC-003, WM-AC-004, WM-AC-005]
depends_on: [WM-T001]
parallel: false
status: implemented
---

# Implement group state and lifecycle eligibility

## Outcome

Container and project states, counts, target sets, and disabled-action reasons
derive consistently from one pure domain policy.

## Expected changes

- Implement group counts and state precedence.
- Implement conservative start, stop, and individual-remove eligibility.
- Derive exact ordered group target lists.
- Represent stale, disconnected, unknown, and in-flight restrictions.

## Verification

Run a state/action matrix including all known and unknown states and empty target
sets.

## Done when

UI code can render policy decisions without inventing local rules.
