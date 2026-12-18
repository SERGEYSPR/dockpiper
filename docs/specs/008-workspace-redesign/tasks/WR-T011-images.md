---
id: WR-T011
feature: 008-workspace-redesign
requirements: [WR-FR-006]
acceptance: [WR-AC-006]
depends_on: [WR-T010]
parallel: false
status: done
---

# Rebuild the local Images inventory

[Task index](README.md) · [Requirements](../spec.md) · References [04](<../../../../references/Images workspace with open action menu-4.png>)

## Outcome

Local images are searchable by identity, grouped by image ID and filterable by usage.

## Expected changes

Reconcile rows by full ID. Present repository, tag chips, short ID, relative age, size and usage. Preserve digest and dangling identity. Add Inspect, Copy ID and eligible Remove in the menu.

**Files or modules**

- `src/app/image_view.rs`
- `src/domain/images.rs`
- `src/app/style.css`

## Verification

WR-AC-006 — Test multiple tags, registry ports, untagged images, an absent size, a stopped reference and refresh with a menu open. Check the clipboard contains the full ID.

## Done when

Each image appears once and a stale or used image cannot be removed. Record the focused checks and results in [evidence](../evidence.md#wr-t011) or the linked change.
