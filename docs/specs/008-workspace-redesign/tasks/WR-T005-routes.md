---
id: WR-T005
feature: 008-workspace-redesign
requirements: [WR-FR-003]
acceptance: [WR-AC-003]
depends_on: [WR-T004]
parallel: false
status: done
---

# Preserve navigation, breadcrumbs and page filters

[Task index](README.md) · [Requirements](../spec.md) · References [01](<../../../../references/Dockyard Container Management Dashboard-1.png>), [03](<../../../../references/Storefront compose project logs-3.png>), [04](<../../../../references/Images workspace with open action menu-4.png>), [05](<../../../../references/Storefront_pgdata volume details-5.png>), [06](<../../../../references/Live container metrics for api-1-6.png>)

## Outcome

Returning from details restores the originating list, filter, selection and scroll position.

## Expected changes

Replace implicit detail precedence and the shared query with typed destinations, per-page state and an origin for Back. Bind the sidebar and breadcrumbs to the active destination. Cancel stale observation on exit.

**Files or modules**

- `src/app/mod.rs`
- `src/app/shell.rs`

## Verification

WR-AC-003 — Filter Containers, open a child, switch to Images, use another filter and return. Exercise Back after external removal and a late inspect response. Check only one active destination.

## Done when

No stale resource renders under a new identity and no page inherits another page’s filter. Record the focused checks and results in [evidence](../evidence.md#wr-t005) or the linked change.
