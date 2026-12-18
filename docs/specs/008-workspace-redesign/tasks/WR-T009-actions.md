---
id: WR-T009
feature: 008-workspace-redesign
requirements: [WR-FR-005]
acceptance: [WR-AC-005]
depends_on: [WR-T008]
parallel: false
status: done
---

# Place lifecycle actions and confirmations consistently

[Task index](README.md) · [Requirements](../spec.md) · References [01](<../../../../references/Dockyard Container Management Dashboard-1.png>), [03](<../../../../references/Storefront compose project logs-3.png>), [04](<../../../../references/Images workspace with open action menu-4.png>), [06](<../../../../references/Live container metrics for api-1-6.png>)

## Outcome

A user can operate a container or collapsed project without accidentally opening details or changing the target.

## Expected changes

Keep the primary start or stop action inline and move secondary actions to an accessible menu. Expose both eligible actions on mixed projects. Reuse existing exact-target removal and project deletion dialogs, busy states, phase results and retry.

**Files or modules**

- `src/app/workload_view.rs`
- `src/app/mod.rs`
- `src/app/style.css`

## Verification

WR-AC-005 — Test cancellation, double activation, stale inventory, stopped removal, mixed start and stop, and partial network cleanup. On isolated Engine resources confirm preserved images, volumes and unrelated networks.

## Done when

The confirmed scope is unchanged and refreshed state and per-target results agree with the Engine. Record the focused checks and results in [evidence](../evidence.md#wr-t009) or the linked change.
