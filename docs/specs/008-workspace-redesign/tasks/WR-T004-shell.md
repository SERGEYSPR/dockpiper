---
id: WR-T004
feature: 008-workspace-redesign
requirements: [WR-FR-002]
acceptance: [WR-AC-002]
depends_on: [WR-T002, WR-T003]
parallel: false
status: done
---

# Constrain the sidebar and reposition the header

[Task index](README.md) · [Requirements](../spec.md) · References [01](<../../../../references/Dockyard Container Management Dashboard-1.png>), [02](<../../../../references/Docker Engine Connection Settings-2.png>), [10](<../../../../references/Dockyard overview dashboard-10.png>)

## Outcome

Page changes and endpoint length leave the workspace edge fixed at a given window size.

## Expected changes

Build the full-height brand rail, compact local Engine summary, navigation and bottom status. Move window controls and a breadcrumb slot into the content header. Collapse navigation at narrow widths. Retain the current product identity.

**Files or modules**

- `src/app/shell.rs`
- `src/app/style.css`
- `src/app/mod.rs`

## Verification

WR-AC-002 — Switch across lists and details with both socket paths. Measure the same boundary within one logical pixel at each fixed width. Check title drag, maximize, close, and keyboard access when collapsed.

## Done when

The sidebar stays stable and long diagnostics can be read without widening it. Record the focused checks and results in [evidence](../evidence.md#wr-t004) or the linked change.
