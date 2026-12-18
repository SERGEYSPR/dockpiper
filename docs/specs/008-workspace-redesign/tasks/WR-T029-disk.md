---
id: WR-T029
feature: 008-workspace-redesign
requirements: [WR-FR-014]
acceptance: [WR-AC-014]
depends_on: [WR-T027]
parallel: false
status: done
---

# Report measured resource usage and volume sizes

[Task index](README.md) · [Requirements](../spec.md) · References [05](<../../../../references/Storefront_pgdata volume details-5.png>), [10](<../../../../references/Dockyard overview dashboard-10.png>)

## Outcome

Storage cards show measured values with honest units and visibly missing data where measurement is unavailable.

## Expected changes

Define an on-demand usage query and freshness policy. Normalize image, volume and build-cache accounting. Only show a proportional bar for compatible totals and a capacity when known. Link review to filtered inventories without executing cleanup.

**Files or modules**

- `src/docker/gateway.rs`
- `src/docker/bollard.rs`
- `src/domain/resources.rs`
- `src/sync.rs`
- `src/app/overview_view.rs`
- `src/app/volume_view.rs`

## Verification

WR-AC-014 — Test shared layers, unknown size, partial replies, expensive queries, timeouts and repeated navigation. Compare measurements with isolated Engine usage data and validate no global prune request.

## Done when

No double counting, invented capacity or unbounded refresh work occurs. Record the focused checks and results in [evidence](../evidence.md#wr-t029) or the linked change.
