---
id: WR-T034
feature: 008-workspace-redesign
requirements: [WR-FR-016]
acceptance: [WR-AC-016]
depends_on: [WR-T033]
parallel: false
status: done
---

# Exercise live refresh, memory bounds and failure recovery

[Task index](README.md) · [Requirements](../spec.md) · References [01](<../../../../references/Dockyard Container Management Dashboard-1.png>), [03](<../../../../references/Storefront compose project logs-3.png>), [04](<../../../../references/Images workspace with open action menu-4.png>), [05](<../../../../references/Storefront_pgdata volume details-5.png>), [06](<../../../../references/Live container metrics for api-1-6.png>), [08](<../../../../references/Storefront network details and containers-8.png>), [10](<../../../../references/Dockyard overview dashboard-10.png>)

## Outcome

Long-running updates preserve context, cancel obsolete work and report partial results accurately.

## Expected changes

Exercise large inventories, event bursts, stream churn, daemon interruption and failed categories. Record environment, timings, peak memory and observer counts. Reuse isolated fixtures and exact-ID cleanup.

**Files or modules**

- `tests/`
- `src/sync.rs`
- `src/app/`
- `docs/specs/008-workspace-redesign/evidence.md`

## Verification

WR-AC-016 — Run the real GTK application with an isolated Engine. Change resources externally, interrupt a connection during observation, reopen pages and verify no cross-selection data, orphan streams or unsafe retries.

## Done when

Reconnection restores authoritative data, unrelated resources survive and the recorded run demonstrates bounded retention. Record the focused checks and results in [evidence](../evidence.md#wr-t034) or the linked change.
