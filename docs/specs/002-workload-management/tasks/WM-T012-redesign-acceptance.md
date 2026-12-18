---
id: WM-T012
feature: 002-workload-management
requirements: [WM-FR-013, WM-FR-015, WM-FR-016, WM-FR-017, WM-FR-018, WM-FR-019, WM-FR-020, WM-NFR-003, WM-NFR-005, WM-NFR-006]
acceptance: [WM-AC-007, WM-AC-008, WM-AC-009, WM-AC-010]
depends_on: [WM-T011]
parallel: false
status: in-progress
---

# Complete redesign accessibility and acceptance

## Outcome

The replacement workload renderer is responsive, keyboard and assistive-
technology usable, theme-safe, and supported by graphical and real-Engine
evidence.

## Expected changes

- Complete responsive column degradation and semantic status styling.
- Verify focus, accessible names, hierarchy state, and disabled reasons.
- Remove the obsolete card/expander and inline confirmation renderers.
- Record automated, graphical, event-refresh, and Engine fixture evidence.

## Verification

Run standard Rust gates, focused component tests, light/dark and width
screenshots, keyboard/AT smoke, and exact-resource Docker lifecycle fixtures.

## Done when

WM-AC-007 through WM-AC-010 pass and no old renderer remains reachable.
