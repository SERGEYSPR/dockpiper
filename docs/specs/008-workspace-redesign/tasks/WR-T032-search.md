---
id: WR-T032
feature: 008-workspace-redesign
requirements: [WR-FR-015]
acceptance: [WR-AC-015]
depends_on: [WR-T027, WR-T021, WR-T024]
parallel: false
status: done
---

# Open local resources from Ctrl K

[Task index](README.md) · [Requirements](../spec.md) · References [01](<../../../../references/Dockyard Container Management Dashboard-1.png>), [02](<../../../../references/Docker Engine Connection Settings-2.png>), [03](<../../../../references/Storefront compose project logs-3.png>), [04](<../../../../references/Images workspace with open action menu-4.png>), [05](<../../../../references/Storefront_pgdata volume details-5.png>), [06](<../../../../references/Live container metrics for api-1-6.png>), [08](<../../../../references/Storefront network details and containers-8.png>), [10](<../../../../references/Dockyard overview dashboard-10.png>)

## Outcome

A keyboard user can jump directly to an observed project, container, image, volume or network.

## Expected changes

Build an in-memory palette grouped by kind with name, service, tag and ID matches. Resolve by stable identity on activation. Restore original focus on Escape. Keep page filters independent and exclude destructive actions.

**Files or modules**

- `src/app/shell.rs`
- `src/app/mod.rs`
- `src/app/search.rs`

## Verification

WR-AC-015 — Search ambiguous names and partial IDs, remove a matching resource while open, activate each kind and press Escape from a filtered list. Check no Engine calls occur on typing.

## Done when

Every result opens the intended detail or explains its disappearance and no stale selection is activated. Record the focused checks and results in [evidence](../evidence.md#wr-t032) or the linked change.
