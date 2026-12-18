# Tasks 004: Container Inspection

| Order | Task | Depends on | Parallel |
| --- | --- | --- | --- |
| 1 | [CI-T001 Inspect details](CI-T001-inspect-details.md) | R1, R2 | No |
| 2 | [CI-T002 Logs](CI-T002-logs.md) | CI-T001 | Yes |
| 3 | [CI-T003 Statistics](CI-T003-statistics.md) | CI-T001 | Yes |
| 4 | [CI-T004 Lifecycle and redaction](CI-T004-lifecycle-redaction.md) | CI-T002, CI-T003 | No |
| 5 | [CI-T006 Viewport continuity](CI-T006-viewport-continuity.md) | CI-T004 | No |
| 6 | [CI-T005 Feature acceptance](CI-T005-feature-acceptance.md) | CI-T006 | No |

The [workspace sequence](../../008-workspace-redesign/tasks/README.md)
extends CI-AC-005/006/008 through WR-T015–019. WR-T025–026 own the
independently cancellable project log view.
