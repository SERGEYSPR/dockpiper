---
id: WR-T026
feature: 008-workspace-redesign
requirements: [WR-FR-009]
acceptance: [WR-AC-009]
depends_on: [WR-T025]
parallel: false
status: done
---

# Add service filtering and follow to project Logs

[Task index](README.md) · [Requirements](../spec.md) · References [03](<../../../../references/Storefront compose project logs-3.png>)

## Outcome

Project Logs can show all covered replicas or a chosen service with clear live and partial states.

## Expected changes

Reuse the console and add source labels, service selection, text search and follow. Retain the reader’s viewport when changing filters. Describe uncovered sources and support targeted retry.

**Files or modules**

- `src/app/project_view.rs`
- `src/app/inspection_view.rs`
- `src/app/mod.rs`

## Verification

WR-AC-009 — Run a two-service project with one scaled service. Filter by service and text, stop a replica and leave the tab. Confirm source labels, ordering, stream cancellation and memory bounds.

## Done when

A user can isolate one service and recognize incomplete output without losing other streams. Record the focused checks and results in [evidence](../evidence.md#wr-t026) or the linked change.
