---
id: WR-T022
feature: 008-workspace-redesign
requirements: [WR-FR-012]
acceptance: [WR-AC-012]
depends_on: [WR-T010]
parallel: false
status: done
---

# Show local Engine diagnostics in Settings

[Task index](README.md) · [Requirements](../spec.md) · References [02](<../../../../references/Docker Engine Connection Settings-2.png>)

## Outcome

The sidebar engine control and Settings explain the effective local endpoint, version, state and recovery options.

## Expected changes

Expose configured, environment, rootless or system source, effective socket and available Engine/API versions. Show actionable errors for unsupported schemes, missing sockets, incompatible versions and access failures. Keep diagnostics redacted.

**Files or modules**

- `src/docker/endpoint.rs`
- `src/domain/connection.rs`
- `src/app/shell.rs`
- `src/app/mod.rs`
- `src/app/settings_view.rs`

## Verification

WR-AC-012 — Exercise all four precedence cases and failures with isolated sockets. Check a long path, reconnect and an unsupported remote endpoint. Ensure no silent fallback or elevated action.

## Done when

The actual connection source and failure are clear and opening Settings never changes the active Engine. Record the focused checks and results in [evidence](../evidence.md#wr-t022) or the linked change.
