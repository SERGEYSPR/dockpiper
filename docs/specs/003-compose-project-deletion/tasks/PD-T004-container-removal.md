---
id: PD-T004
feature: 003-compose-project-deletion
requirements: [PD-FR-009, PD-FR-010, PD-FR-011, PD-FR-014, PD-FR-016]
acceptance: [PD-AC-005, PD-AC-006]
depends_on: [PD-T003]
parallel: false
status: implemented; real Engine drift fixture pending
---

# Implement membership revalidation and container removal

## Outcome

After a successful stop phase, new unconfirmed project members abort the
operation; otherwise confirmed containers are removed without force or volumes.

## Expected changes

- Refresh and compare exact current project member IDs to the plan.
- Require new confirmation for added IDs.
- Remove confirmed containers and record per-target outcomes.
- Refresh and prove no project container remains before releasing the barrier.

## Verification

Test new-member drift, externally absent targets, partial removal failure,
non-forced parameters, and volume-preservation flags.

## Done when

PD-AC-005 and PD-AC-006 pass and network cleanup cannot begin on a failed
container barrier.
