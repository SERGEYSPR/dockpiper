---
id: CI-T006
feature: 004-container-inspection
requirements: [CI-FR-013]
acceptance: [CI-AC-008]
depends_on: [CI-T004]
parallel: false
status: done
---

# Preserve inspection viewport continuity

## Outcome

Live details, log, and statistics delivery updates the selected container's
persistent inspection widgets without changing tabs or resetting scroll.

## Expected changes

- Construct the inspection page and tab hierarchy once per application view.
- Update labels and text buffers in place for the current selection.
- Preserve Overview, Logs, Stats, and Inspect scroll owners across updates.
- Reset the viewport only when the selected container generation changes.

## Verification

Wait through multiple statistics intervals after scrolling Overview, Logs, and
Inspect, and confirm Stats values continue changing without tab replacement.

## Done when

CI-AC-008 passes in a graphical real-Engine session.
