---
id: WR-T015
feature: 008-workspace-redesign
requirements: [WR-FR-005, WR-FR-008]
acceptance: [WR-AC-005, WR-AC-008]
depends_on: [WR-T010]
parallel: false
status: done
---

# Rebuild the container header and tabs

[Task index](README.md) · [Requirements](../spec.md) · References [06](<../../../../references/Live container metrics for api-1-6.png>)

## Outcome

A user can identify and operate the selected container without leaving its inspection page.

## Expected changes

Show breadcrumb, cube, name, state, image reference and published bindings. Reuse eligible lifecycle actions and anchored menus. Keep Overview, Logs, Stats and Inspect mounted through updates.

**Files or modules**

- `src/app/inspection_view.rs`
- `src/app/mod.rs`

## Verification

WR-AC-005, WR-AC-008 — Switch between same-service replicas. Deliver a late response from the previous selection and stop the current container. Check action sensitivity and tab and scroll continuity.

## Done when

Only the selected ID controls the header, observations and lifecycle requests. Record the focused checks and results in [evidence](../evidence.md#wr-t015) or the linked change.
