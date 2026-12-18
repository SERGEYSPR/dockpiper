---
id: WR-T053
feature: 008-workspace-redesign
requirements: [WX-FR-053]
acceptance: [WX-AC-053]
depends_on: [WR-T030]
parallel: false
status: done
---

# Define and activate remote connection profiles

[Task index](extensions.md) · [Requirements](../extensions.md) · References [02](<../../../../references/Docker Engine Connection Settings-2.png>)

Approved for this release under the [extension contract](../contracts/extensions.md).

## Outcome

A user can test and explicitly select an approved remote profile without leaking local session state.

## Expected changes

Require a separate transport and trust decision, credential storage, remote identity display and connection isolation. Amend the local-only contract before implementing SSH.

**Files or modules**

- `src/docker/endpoint.rs`
- `src/domain/connection.rs`
- `src/app/settings_view.rs`
- `src/sync.rs`

## Verification

WX-AC-053 — Use a controlled test endpoint. Check failed trust, canceled switch, an unavailable profile and two Engines with identical resource names.

## Done when

No silent fallback, credential disclosure or cross-Engine action is possible. Record the focused checks and results in [evidence](../evidence.md#wr-t053) or the linked change.
