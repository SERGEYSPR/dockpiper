# Native Docker Client Specifications

This directory is the source of truth for the native Linux Docker client.
Development follows a specification-driven workflow: product intent is refined
into feature specifications, technical plans, contracts, executable tasks, and
acceptance evidence in that order.

## Document authority

When artifacts disagree, resolve the conflict at the highest applicable level:

1. [Project constitution](constitution.md)
2. [Product specification](product/spec.md)
3. [Product roadmap](product/roadmap.md)
4. Feature `spec.md`
5. Approved architecture decisions and feature `plan.md`
6. Feature models and contracts
7. Task files
8. Source code and tests

Code does not silently redefine the specification. A behavior change starts in
the owning specification and flows downward through its derived artifacts.

## Product documents

- [Constitution](constitution.md): non-negotiable engineering and safety rules.
- [Development process](PROCESS.md): artifact lifecycle, quality gates, task
  states, and change control.
- [Product specification](product/spec.md): product goals, users, scope, and
  product-level requirements.
- [Roadmap](product/roadmap.md): ordered, independently demonstrable feature
  slices.
- [Product traceability](product/traceability.md): product requirements and
  acceptance mapped to owning feature evidence.
- [Glossary](product/glossary.md): shared Docker and product terminology.

## Feature specifications

| ID | Feature | Specification | Status |
| --- | --- | --- | --- |
| 001 | Engine inventory | [spec](specs/001-engine-inventory/spec.md) | Planned |
| 002 | Workload management | [spec](specs/002-workload-management/spec.md) | Planned |
| 003 | Compose project deletion | [spec](specs/003-compose-project-deletion/spec.md) | Planned |
| 004 | Container inspection | [spec](specs/004-container-inspection/spec.md) | Planned |
| 005 | Image management | [spec](specs/005-image-management/spec.md) | Planned |
| 006 | Volume management | [spec](specs/006-volume-management/spec.md) | In progress |
| 007 | Hardening and release | [spec](specs/007-hardening-release/spec.md) | Planned |
| 008 | GTK 4 workspace redesign | [spec](specs/008-workspace-redesign/spec.md) · [35 tasks](specs/008-workspace-redesign/tasks/README.md) · [20 extension tasks](specs/008-workspace-redesign/tasks/extensions.md) | [Verified](specs/008-workspace-redesign/evidence.md#pa-007) |

Every feature directory contains:

```text
spec.md            What and why: requirements and acceptance scenarios
research.md        Evidence and resolved technical unknowns
plan.md            How the feature will be implemented
data-model.md      Application-owned state and invariants
contracts/         Boundary and behavior contracts
checklist.md       Specification quality gate
tasks/             Small implementation tasks with traceability metadata
```

## Architecture decisions

- [ADR-001: Rust, GTK 4, libadwaita, and Relm4](decisions/ADR-001-rust-gtk-relm4.md)
- [ADR-002: Direct Docker Engine API boundary](decisions/ADR-002-engine-api-boundary.md)
- [ADR-003: Compose grouping from canonical labels](decisions/ADR-003-compose-label-grouping.md)
- [ADR-005: Workspace release amendment](decisions/ADR-005-workspace-release.md)
- [ADR-004: Down-equivalent project deletion](decisions/ADR-004-project-deletion-semantics.md)

## Starting work

1. Select the first roadmap entry whose dependencies are complete.
2. Review and clarify its `spec.md`.
3. Complete its specification checklist.
4. Review its plan, data model, contracts, and relevant ADRs.
5. Confirm every requirement and acceptance scenario maps to at least one task.
6. Mark the next unblocked task `ready`, then `in-progress`.
7. Implement and verify only that task.
8. Complete the feature acceptance scenarios against a real Docker Engine.
9. Run convergence review and mark the roadmap entry complete.

See [PROCESS.md](PROCESS.md) for the full workflow.
