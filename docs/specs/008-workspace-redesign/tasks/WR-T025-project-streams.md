---
id: WR-T025
feature: 008-workspace-redesign
requirements: [WR-FR-009]
acceptance: [WR-AC-009]
depends_on: [WR-T023, WR-T017]
parallel: false
status: done
---

# Merge project log streams within explicit limits

[Task index](README.md) · [Requirements](../spec.md) · References [03](<../../../../references/Storefront compose project logs-3.png>)

## Outcome

Project observations identify each replica and release resources when the user changes context.

## Expected changes

Define an independent project observation generation. Bound simultaneous streams and total bytes, label each source, order the initial history by time with a deterministic tie break and show partial coverage. Cancel superseded work.

**Files or modules**

- `src/sync.rs`
- `src/domain/logs.rs`
- `src/docker/gateway.rs`

## Verification

WR-AC-009 — Simulate equal timestamps, a stopped replica, a slow source, new membership, more services than the cap and a failed stream. Switch projects and check pending tasks and late events.

## Done when

Healthy sources keep working, skipped or failed sources are reported and all old streams stop. Record the focused checks and results in [evidence](../evidence.md#wr-t025) or the linked change.
