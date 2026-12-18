---
id: WR-T033
feature: 008-workspace-redesign
requirements: [WR-FR-016]
acceptance: [WR-AC-016]
depends_on: [WR-T016, WR-T019, WR-T026, WR-T028, WR-T029, WR-T031, WR-T032]
parallel: false
status: done
---

# Verify keyboard, contrast and responsive behavior

[Task index](README.md) · [Requirements](../spec.md) · References [01](<../../../../references/Dockyard Container Management Dashboard-1.png>), [02](<../../../../references/Docker Engine Connection Settings-2.png>), [03](<../../../../references/Storefront compose project logs-3.png>), [04](<../../../../references/Images workspace with open action menu-4.png>), [05](<../../../../references/Storefront_pgdata volume details-5.png>), [06](<../../../../references/Live container metrics for api-1-6.png>), [08](<../../../../references/Storefront network details and containers-8.png>), [10](<../../../../references/Dockyard overview dashboard-10.png>)

## Outcome

Every implemented destination and action is keyboard reachable and readable at the supported widths.

## Expected changes

Run a per-page matrix for light, dark, high contrast, enlarged text, long identities and narrow navigation. Correct focus order, roles, labels and clipping. Capture missing empty, error and confirmation states.

**Files or modules**

- `src/app/`
- `tests/`
- `docs/specs/008-workspace-redesign/evidence.md`

## Verification

WR-AC-016 — Use keyboard-only navigation and inspect accessibility names for rows, tabs, menus, chart values, dialog defaults and feedback. Resize and refresh while focus is inside a menu.

## Done when

Evidence covers every implemented page and there is no unreachable action or color-only status. Record the focused checks and results in [evidence](../evidence.md#wr-t033) or the linked change.
