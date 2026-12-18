# Product Roadmap

The product is decomposed into independently demonstrable specification slices.
IDs are immutable traceability anchors.

Status legend: `planned`, `in-progress`, `done`

| ID | Feature | Intent and demonstrable result | Scope boundary | Depends on | Status | Specification |
| --- | --- | --- | --- | --- | --- | --- |
| R1 | Engine inventory | Launch, connect to a local Engine, and display live resource inventories | Read-only Engine discovery; no lifecycle actions | — | planned | [001](../specs/001-engine-inventory/spec.md) |
| R2 | Workload management | Display Docker Desktop-style groups and start/stop existing containers | Container and group lifecycle; project deletion deferred | R1 | in-progress | [002](../specs/002-workload-management/spec.md) |
| R3 | Compose project deletion | Delete a project with down-equivalent container and network cleanup | No volume/image deletion and no Compose file execution | R2 | in-progress | [003](../specs/003-compose-project-deletion/spec.md) |
| R4 | Container inspection | Inspect configuration, health, logs, and live statistics | Read-only; no exec or file editing | R1, R2 | in-progress | [004](../specs/004-container-inspection/spec.md) |
| R5 | Image management | Inspect and safely remove local images | No registry/build/tag/prune operations | R1 | in-progress | [005](../specs/005-image-management/spec.md) |
| R6 | Volume management | Inspect and safely remove unused named volumes | No browsing/create/backup/prune | R1 | in-progress | [006](../specs/006-volume-management/spec.md) |
| R7 | Hardening and release | Deliver recovery, diagnostics, accessibility, packages, and convergence evidence | No new product capabilities | R1-R6 | planned | [007](../specs/007-hardening-release/spec.md) |

## Workspace redesign

The [GTK 4 and libadwaita plan](../specs/008-workspace-redesign/plan.md)
spans the existing features. The [Containers review](../specs/008-workspace-redesign/evidence.md#wr-t010)
and [35-task local workspace checkpoint](../specs/008-workspace-redesign/evidence.md#wr-t035)
passed. The [20 additional tasks](../specs/008-workspace-redesign/tasks/extensions.md)
were completed for the same release under PR-012. The combined workspace
passed [PA-007](../specs/008-workspace-redesign/evidence.md#pa-007) on 2026-12-15.
R1–R7 retain their individual acceptance work. R7 owns package installation
checks and final product convergence.

## Execution guidance

- Complete R1 first.
- R2 depends on R1 and unlocks R3.
- R4, R5, and R6 may proceed independently after R1; R4 also consumes the
  workload selection model from R2.
- R7 validates and packages the converged product after feature behavior is
  complete.
- If a slice becomes too large for one specification cycle, add a child
  roadmap rather than expanding an implementation task indefinitely.
