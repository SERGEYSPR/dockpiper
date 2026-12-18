---
id: WR-T008
feature: 008-workspace-redesign
requirements: [WR-FR-004]
acceptance: [WR-AC-004]
depends_on: [WR-T006, WR-T007]
parallel: false
status: done
---

# Render the aligned Containers table

[Task index](README.md) · [Requirements](../spec.md) · References [01](<../../../../references/Dockyard Container Management Dashboard-1.png>)

## Outcome

Name, status, image, ports and actions line up for projects, standalone rows and replicas.

## Expected changes

Share column sizing between header and keyed rows. Use folder bands, chevrons, indented cubes, text states, a grouping toggle, status filter and counts footer. Preserve searchable IDs in details. Show plain bindings when the launch target is unknown.

**Files or modules**

- `src/app/workload_view.rs`
- `src/app/style.css`
- `src/app/shell.rs`

## Verification

WR-AC-004 — Expand both fixture projects. Compare cell boundaries, 8 total, 6 running and 2 stopped. Resize with long names and multiple ports. Verify missing metrics and unsupported controls are absent.

## Done when

Headers stay aligned, row focus survives refresh and name, state and actions remain reachable. Record the focused checks and results in [evidence](../evidence.md#wr-t008) or the linked change.
