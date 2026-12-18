---
id: WR-T013
feature: 008-workspace-redesign
requirements: [WR-FR-007]
acceptance: [WR-AC-007]
depends_on: [WR-T010]
parallel: false
status: done
---

# Introduce adaptive list and detail panes for volumes

[Task index](README.md) · [Requirements](../spec.md) · References [05](<../../../../references/Storefront_pgdata volume details-5.png>), [07](<../../../../references/Dockyard Builds_ storefront-api success-7.png>), [08](<../../../../references/Storefront network details and containers-8.png>)

## Outcome

A user can switch between named volumes while keeping search results visible at wide widths.

## Expected changes

Extract a searchable list and detail layout with separate scrolling, keyed selection, a clear empty state and narrow Back navigation. Show attachment counts until measured size is available. Drop obsolete detail responses.

**Files or modules**

- `src/app/volume_view.rs`
- `src/app/shell.rs`
- `src/app/mod.rs`

## Verification

WR-AC-007 — Filter five fixture volumes, switch selection rapidly, remove a selected item externally and resize across the collapse threshold. Check long names and preserved search state.

## Done when

Visible details always match the selected name and narrow navigation restores the list. Record the focused checks and results in [evidence](../evidence.md#wr-t013) or the linked change.
