# Implementation Plan 002: Workload Management

## Summary

Build a pure workload classifier and derived group model over the feature 001
container inventory, then render it as an expandable Relm4 component with
individual and bounded group lifecycle commands.

The [previous redesign](docker-desktop-redesign-plan.md) records the historical
baseline. Follow the [workspace contract](../008-workspace-redesign/contracts/workspace.md)
for grouped and flat presentation, activation, visual roles and navigation.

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
src/app/mod.rs                   root coordination and modal confirmations
src/app/shell.rs                 header, navigation, connection status
src/app/workload_view.rs         keyed hierarchy, rows, actions, responsiveness
src/app/style.css                theme-aware workload styling
```

## Processing flow

1. Receive a normalized container category.
2. Classify every container by exact project label.
3. Sort projects case-insensitively with exact tie-breakers.
4. Sort project members by service, display name, then full ID.
5. Derive counts, group state, and action eligibility.
6. Reconcile stable UI identity with current expansion and selection.
7. Apply text and status filters to a projection of the complete tree.
8. Render ordered project sections followed by Standalone, or flat rows.

## Presentation flow

The Containers page uses a persistent keyed hierarchy rather than rebuilding
the complete widget tree after every inventory event. Project rows retain
expansion by exact project name; container rows retain selection by full ID.
Search may reveal a matching child without replacing remembered expansion.

Use Name, Status, Image, Ports and Actions. Keep name, state and actions
available on narrow windows. Show IDs in inspection and support ID searches.
Use separate disclosure and name controls. Until WR-T023 provides Services,
retain the project name toggle. Activation of a menu or lifecycle control
must never trigger row activation or change expansion.

Apply scoped blue selection and semantic colors, preserve libadwaita focus,
system high contrast and light/dark support. Enable Ctrl K with WR-T032.
No list-wide measurement, charts in the table or bulk controls are included.

## Action flow

Individual and group commands create exact full-ID target lists from the current
fresh inventory. Controls enter in-flight state. A coordinator executes
applicable operations with bounded concurrency and records succeeded, skipped,
failed, and cancelled outcomes. Inventory refresh determines final row state.

Individual remove has a confirmation dialog and uses non-forced deletion.
Project deletion remains owned by feature 003; this view reuses its existing
coordinator and confirmation-plan contract.

Confirmations use a focused modal dialog. Project lifecycle and deletion
actions remain reachable while the project is collapsed. Results use visible
non-blocking feedback and preserve per-target partial failures.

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
- Presentation projection and grouped and flat ordering tests.
- Column hierarchy, responsive-width, light/dark, keyboard, and
  assistive-technology graphical checks.
