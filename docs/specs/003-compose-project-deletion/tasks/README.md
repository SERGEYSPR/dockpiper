# Tasks 003: Compose Project Deletion

| Order | Task | Depends on | Parallel |
| --- | --- | --- | --- |
| 1 | [PD-T001 Ownership and immutable plan](PD-T001-ownership-plan.md) | R2 | No |
| 2 | [PD-T002 Confirmation UI](PD-T002-confirmation-ui.md) | PD-T001 | No |
| 3 | [PD-T003 Stop phase](PD-T003-stop-phase.md) | PD-T002 | No |
| 4 | [PD-T004 Revalidation and container removal](PD-T004-container-removal.md) | PD-T003 | No |
| 5 | [PD-T005 Network cleanup](PD-T005-network-cleanup.md) | PD-T004 | No |
| 6 | [PD-T006 Results, recovery, and retry](PD-T006-results-recovery.md) | PD-T005 | No |
| 7 | [PD-T007 Feature acceptance](PD-T007-feature-acceptance.md) | PD-T006 | No |

Destructive phases are intentionally sequential and are not parallel tasks.

