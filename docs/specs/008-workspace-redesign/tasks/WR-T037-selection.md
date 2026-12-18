---
id: WR-T037
feature: 008-workspace-redesign
requirements: [WX-FR-037]
acceptance: [WX-AC-037]
depends_on: [WR-T010]
parallel: false
status: done
---

# Add bulk selection for permitted lifecycle actions

[Task index](extensions.md) · [Requirements](../extensions.md) · References [01](<../../../../references/Dockyard Container Management Dashboard-1.png>), [04](<../../../../references/Images workspace with open action menu-4.png>)

Approved for this release under the [extension contract](../contracts/extensions.md).

## Outcome

Visible-row selection names exactly which containers a bulk start or stop will target.

## Expected changes

Define visible selection, header tri-state, eligibility summary and partial results. Exclude bulk deletion. Leave image checkboxes absent until an image batch action exists.

**Files or modules**

- `src/app/workload_view.rs`
- `src/domain/actions.rs`
- `src/app/mod.rs`

## Verification

WX-AC-037 — Filter, select, change inventory and review eligible IDs. Include mixed outcomes and a vanished member.

## Done when

Hidden and ineligible targets cannot enter the submitted batch. Record the focused checks and results in [evidence](../evidence.md#wr-t037) or the linked change.
