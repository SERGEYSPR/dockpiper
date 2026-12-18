---
id: WR-T016
feature: 008-workspace-redesign
requirements: [WR-FR-008]
acceptance: [WR-AC-008]
depends_on: [WR-T015]
parallel: false
status: done
---

# Structure container Overview and Inspect

[Task index](README.md) · [Requirements](../spec.md) · References [06](<../../../../references/Live container metrics for api-1-6.png>)

## Outcome

Runtime, health, configuration and raw inspection are readable without exposing environment values by default.

## Expected changes

Group identity, timestamps, runtime settings, ports, networks, mounts, labels and environment. Preserve explicit reveal, searchable inspect JSON and copy behavior. Clear reveal state on selection change.

**Files or modules**

- `src/app/inspection_view.rs`
- `src/domain/container_details.rs`

## Verification

WR-AC-008 — Inspect stopped, unhealthy and partially populated fixtures. Search and copy JSON, change selection after reveal and check diagnostics for sensitive content. Scroll during updates.

## Done when

All CI-FR-002 fields remain available and reveal, copy and redaction rules hold. Record the focused checks and results in [evidence](../evidence.md#wr-t016) or the linked change.
