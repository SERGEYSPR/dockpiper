---
id: WR-T054
feature: 008-workspace-redesign
requirements: [WX-FR-054]
acceptance: [WX-AC-054]
depends_on: [WR-T015, WR-T022]
parallel: false
status: done
---

# Add an interactive container terminal

[Task index](extensions.md) · [Requirements](../extensions.md) · References [02](<../../../../references/Docker Engine Connection Settings-2.png>), [06](<../../../../references/Live container metrics for api-1-6.png>)

Approved for this release under the [extension contract](../contracts/extensions.md).

## Outcome

An explicitly opened session attaches to the selected running container and closes predictably.

## Expected changes

Define exec permissions, process selection, resize, input, termination and output retention before adding terminal preferences and tab.

**Files or modules**

- `src/app/inspection_view.rs`
- `src/app/settings_view.rs`
- `src/docker/gateway.rs`
- `src/sync.rs`

## Verification

WX-AC-054 — Test session closure, process exit, stopped container, disconnect and selection changes with an isolated target.

## Done when

Session identity is visible, input never crosses targets and terminal content stays out of diagnostics. Record the focused checks and results in [evidence](../evidence.md#wr-t054) or the linked change.
