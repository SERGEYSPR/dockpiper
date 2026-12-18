---
id: WR-T003
feature: 008-workspace-redesign
requirements: [WR-FR-002]
acceptance: [WR-AC-002]
depends_on: [WR-T002]
parallel: false
status: done
---

# Define typography, colors and icons

[Task index](README.md) · [Requirements](../spec.md) · References [01](<../../../../references/Dockyard Container Management Dashboard-1.png>), [02](<../../../../references/Docker Engine Connection Settings-2.png>), [04](<../../../../references/Images workspace with open action menu-4.png>), [05](<../../../../references/Storefront_pgdata volume details-5.png>), [06](<../../../../references/Live container metrics for api-1-6.png>)

## Outcome

Light, dark and high-contrast variants share legible type, status labels and consistent outline icons.

## Expected changes

Move CSS installation from WorkloadView to application startup. Define scoped roles for surface, border, selection, text, focus, danger and status. Add reusable local icons with fallbacks and license records.

**Files or modules**

- `src/app/style.css`
- `src/app/workload_view.rs`
- `src/app/mod.rs`
- `data/`

## Verification

WR-AC-002 — Launch with light and dark preferences and high contrast. Enlarge text, navigate by keyboard and remove a themed icon source. Check focus, disabled controls and color-independent state text.

## Done when

The visual roles work before any inventory widget exists and icons resolve offline. Record the focused checks and results in [evidence](../evidence.md#wr-t003) or the linked change.
