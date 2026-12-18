---
id: WR-T020
feature: 008-workspace-redesign
requirements: [WR-FR-011]
acceptance: [WR-AC-011]
depends_on: [WR-T013]
parallel: false
status: done
---

# Add a read-only Networks workspace

[Task index](README.md) · [Requirements](../spec.md) · References [08](<../../../../references/Storefront network details and containers-8.png>)

## Outcome

Users can search the current inventory and inspect network identity without exposing management actions.

## Expected changes

Reuse the split layout for network name, ID, driver, scope, flags and labels. Key selection by network ID and distinguish stale, empty and missing results. Keep project cleanup separate.

**Files or modules**

- `src/app/mod.rs`
- `src/app/shell.rs`
- `src/app/network_view.rs`
- `src/domain/resources.rs`

## Verification

WR-AC-011 — Test built-in networks, duplicate names, project labels, missing optional data and a removed selection. Confirm the page cannot submit create, connect, disconnect or removal requests.

## Done when

The page lists only observed networks and every detail belongs to the selected ID. Record the focused checks and results in [evidence](../evidence.md#wr-t020) or the linked change.
