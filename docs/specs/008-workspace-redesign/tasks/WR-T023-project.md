---
id: WR-T023
feature: 008-workspace-redesign
requirements: [WR-FR-005, WR-FR-013]
acceptance: [WR-AC-005, WR-AC-013]
depends_on: [WR-T010, WR-T015]
parallel: false
status: done
---

# Open Compose projects and their services

[Task index](README.md) · [Requirements](../spec.md) · References [01](<../../../../references/Dockyard Container Management Dashboard-1.png>), [03](<../../../../references/Storefront compose project logs-3.png>)

## Outcome

Project name activation opens a service list while the chevron still expands the original table independently.

## Expected changes

Route by exact Compose label. Show project counts, services, distinct replicas, one-offs, unknown services and existing eligible group actions. Add return paths from child details. Handle disappearing projects.

**Files or modules**

- `src/app/workload_view.rs`
- `src/app/mod.rs`
- `src/app/project_view.rs`

## Verification

WR-AC-005, WR-AC-013 — Open collapsed and expanded projects, select a replica, return twice, change membership and test partial start. Compare scope with the unfiltered workload group.

## Done when

Identity, actions and navigation remain correct across search, refresh and disappearance. Record the focused checks and results in [evidence](../evidence.md#wr-t023) or the linked change.
