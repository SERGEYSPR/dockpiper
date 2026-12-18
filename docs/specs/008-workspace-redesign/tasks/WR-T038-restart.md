---
id: WR-T038
feature: 008-workspace-redesign
requirements: [WX-FR-038]
acceptance: [WX-AC-038]
depends_on: [WR-T027]
parallel: false
status: done
---

# Add restart for existing containers and groups

[Task index](extensions.md) · [Requirements](../extensions.md) · References [03](<../../../../references/Storefront compose project logs-3.png>), [06](<../../../../references/Live container metrics for api-1-6.png>), [10](<../../../../references/Dockyard overview dashboard-10.png>)

Approved for this release under the [extension contract](../contracts/extensions.md).

## Outcome

Restart is an explicit lifecycle operation with a result for each eligible target.

## Expected changes

Specify eligible states, timeout, bounded concurrency and cancellation. Add the same action to list, detail and dashboard surfaces once supported.

**Files or modules**

- `src/docker/gateway.rs`
- `src/docker/bollard.rs`
- `src/sync.rs`
- `src/app/mod.rs`

## Verification

WX-AC-038 — Use isolated containers to exercise successful restart, one failure, stale state and refresh after partial completion.

## Done when

Every target is identifiable and the refreshed Engine state determines success. Record the focused checks and results in [evidence](../evidence.md#wr-t038) or the linked change.
