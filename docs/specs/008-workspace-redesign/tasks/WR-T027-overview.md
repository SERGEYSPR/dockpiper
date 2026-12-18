---
id: WR-T027
feature: 008-workspace-redesign
requirements: [WR-FR-014]
acceptance: [WR-AC-014]
depends_on: [WR-T012, WR-T014, WR-T020, WR-T023]
parallel: false
status: done
---

# Link resource counts and Compose projects from Overview

[Task index](README.md) · [Requirements](../spec.md) · References [10](<../../../../references/Dockyard overview dashboard-10.png>)

## Outcome

Overview summarizes the current Engine and links each count and project to its workspace.

## Expected changes

Use the same snapshot as the inventories. Show known platform fields, four totals, running count, distinct services and project state. Reuse project action eligibility. Keep Containers as startup destination.

**Files or modules**

- `src/app/overview_view.rs`
- `src/app/mod.rs`
- `src/app/shell.rs`

## Verification

WR-AC-014 — Verify 8 containers, 6 running, 8 images and 5 named volumes and compare networks with their snapshot. Test replicas, stale categories, unavailable data and navigation from each card.

## Done when

Counts describe real resources and stale or unavailable data is distinguishable from zero. Record the focused checks and results in [evidence](../evidence.md#wr-t027) or the linked change.
