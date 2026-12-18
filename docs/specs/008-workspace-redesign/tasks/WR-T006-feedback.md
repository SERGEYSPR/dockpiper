---
id: WR-T006
feature: 008-workspace-redesign
requirements: [WR-FR-003]
acceptance: [WR-AC-003]
depends_on: [WR-T005]
parallel: false
status: done
---

# Unify page controls and recovery states

[Task index](README.md) · [Requirements](../spec.md) · References [01](<../../../../references/Dockyard Container Management Dashboard-1.png>), [04](<../../../../references/Images workspace with open action menu-4.png>), [05](<../../../../references/Storefront_pgdata volume details-5.png>), [10](<../../../../references/Dockyard overview dashboard-10.png>)

## Outcome

Users can distinguish loading, empty, filtered, stale, unavailable and partially completed operations on the affected page.

## Expected changes

Introduce title, count, filter and refresh slots. Route messages by resource and operation instead of joining all prior results. Keep per-target failures and network retry accessible on details. Use short success feedback.

**Files or modules**

- `src/app/shell.rs`
- `src/app/mod.rs`
- `src/app/style.css`

## Verification

WR-AC-003 — Exercise each state, including stale data with failed refresh and partial project cleanup. Clear a filter and retry a failed category. Switch pages while an action completes.

## Done when

Relevant recovery remains available, stale mutations are disabled and idle pages reserve no banner space. Record the focused checks and results in [evidence](../evidence.md#wr-t006) or the linked change.
