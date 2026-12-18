---
id: WR-T031
feature: 008-workspace-redesign
requirements: [WR-FR-012]
acceptance: [WR-AC-012]
depends_on: [WR-T030]
parallel: false
status: done
---

# Add system, light and dark appearance preferences

[Task index](README.md) · [Requirements](../spec.md) · References [02](<../../../../references/Docker Engine Connection Settings-2.png>)

## Outcome

A saved appearance applies consistently to every workspace and follows system changes when selected.

## Expected changes

Reuse local settings storage, provide a reversible preview and preserve system high contrast. Show only meaningful settings sections.

**Files or modules**

- `src/app/settings_view.rs`
- `src/app/style.css`
- `src/app/mod.rs`

## Verification

WR-AC-012 — Switch themes while reading logs and charts. Cancel, save, reopen and simulate an invalid stored choice. Check system mode tracks the desktop.

## Done when

The selected preference survives restart, Cancel restores the old scheme and focus stays visible. Record the focused checks and results in [evidence](../evidence.md#wr-t031) or the linked change.
