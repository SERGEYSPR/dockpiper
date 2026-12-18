---
id: WR-T001
feature: 008-workspace-redesign
requirements: [WR-FR-001]
acceptance: [WR-AC-001]
depends_on: []
parallel: false
status: done
---

# Align the redesign with existing specifications

[Task index](README.md) · [Requirements](../spec.md) · References [01](<../../../../references/Dockyard Container Management Dashboard-1.png>), [03](<../../../../references/Storefront compose project logs-3.png>), [04](<../../../../references/Images workspace with open action menu-4.png>), [05](<../../../../references/Storefront_pgdata volume details-5.png>), [06](<../../../../references/Live container metrics for api-1-6.png>)

## Outcome

Every change to existing behavior has one authoritative owner and a recorded acceptance case.

## Expected changes

Reconcile WM-FR-015–017 and 020, WM-AC-001/008/009, project name activation, color policy and the search exclusion. Keep CI-FR-008 selected-only, scope charts to inspection and define project logs separately. Update affected plans, contracts, checklists and task links. Check the settings, usage, network and event contracts against feature 001 and the scoped actions against features 003, 005 and 006. Keep ADR-001.

**Files or modules**

- `docs/specs/002-workload-management/`
- `docs/specs/004-container-inspection/`
- `docs/specs/008-workspace-redesign/`

## Verification

WR-AC-001 — Compare the old hierarchy, action and theme rules to the new grouped and flat modes. Trace both through their acceptance checks. Confirm no new Engine mutation or change of product name.

## Done when

The decisions and superseded clauses are documented and every active contract agrees. Record the focused checks and results in [evidence](../evidence.md#wr-t001) or the linked change.
