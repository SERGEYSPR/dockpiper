# Implementation Plan 002: Workload Management

## Summary

Build a pure workload classifier and derived group model over the feature 001
container inventory, then render it as an expandable Relm4 component with
individual and bounded group lifecycle commands.

## Constitution check

- Existing resources only: pass.
- Canonical label grouping: pass through ADR-003.
- No force removal: pass.
- Exact destructive targets and confirmation: required.
- Domain boundary: classifier and eligibility have no GTK/Bollard imports.
- Tests colocated with behavior: required.

## Source boundaries

```text
src/domain/workloads.rs          classifier, group state, eligibility
src/domain/actions.rs            per-target and batch results
src/docker/container_actions.rs  start, stop, remove adapter
src/features/workloads/
├── component.rs                 Relm4 owner
├── model.rs                     presentation state
├── rows.rs                      project/container rows
├── search.rs                    query and stable filtering
└── dialogs.rs                   individual removal confirmation
```

## Processing flow

1. Receive a normalized container category.
2. Classify every container by exact project label.
3. Sort projects case-insensitively with exact tie-breakers.
4. Sort project members by service, display name, then full ID.
5. Derive counts, group state, and action eligibility.
6. Reconcile stable UI identity with current expansion and selection.
7. Render groups and standalone rows.

## Action flow

Individual and group commands create exact full-ID target lists from the current
fresh inventory. Controls enter in-flight state. A coordinator executes
applicable operations with bounded concurrency and records succeeded, skipped,
failed, and cancelled outcomes. Inventory refresh determines final row state.

Individual remove has a confirmation dialog and uses non-forced deletion.
Project deletion is not implemented here; its control links to feature 003 once
available.

## Error handling

- Not found after action start is an explicit target outcome.
- A group remains usable after partial failure.
- A stale or disconnected inventory disables mutation controls.
- Unknown states remain visible with conservative action eligibility.

## Test strategy

- Table-driven classification and state aggregation.
- Component tests against a mock action gateway.
- Batch coordinator tests for mixed outcomes and cancellation.
- Real Engine lifecycle fixture with standalone and Compose containers.
- Keyboard and selection continuity smoke tests.

