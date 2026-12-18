---
id: WR-T030
feature: 008-workspace-redesign
requirements: [WR-FR-012]
acceptance: [WR-AC-012]
depends_on: [WR-T022]
parallel: false
status: done
---

# Test and persist a local Unix socket preference

[Task index](README.md) · [Requirements](../spec.md) · References [02](<../../../../references/Docker Engine Connection Settings-2.png>)

## Outcome

Users can test, save and reset a local endpoint without inadvertently replacing a working connection.

## Expected changes

Define user-local settings storage and explicit Save, Cancel, reset and auto-connect behavior. Test in isolation. On successful activation invalidate old selections, pending confirmations, observers and cached snapshots. Preserve endpoint precedence.

**Files or modules**

- `src/docker/endpoint.rs`
- `src/app/mod.rs`
- `src/sync.rs`
- `src/app/settings_view.rs`

## Verification

WR-AC-012 — Test failed probes, unsupported schemes, failed persistence, cancellation, save and restart, reset to discovery, auto-connect off and late replies from the former endpoint.

## Done when

Failed tests leave the active session intact and no operation can cross an Engine change. Record the focused checks and results in [evidence](../evidence.md#wr-t030) or the linked change.
