---
id: WM-T003
feature: 002-workload-management
requirements: [WM-FR-003, WM-FR-005, WM-FR-006, WM-FR-012]
acceptance: [WM-AC-001, WM-AC-002, WM-AC-007]
depends_on: [WM-T002]
parallel: true
status: implemented; graphical-session smoke pending
---

# Render the grouped hierarchy and search

## Outcome

The Containers view renders expandable project rows, child container rows, and
a Standalone section with stable sorting and documented search fields.

WM-T010 previously unified the top level. The revised WM-FR-015 is tracked
in [WR-T007](../../008-workspace-redesign/tasks/WR-T007-grouping.md).

## Expected changes

- Build Relm4 project/container row components.
- Display project counts/state and service/container/image/health/ports.
- Implement search with parent preservation for matching children.
- Add loading, empty, stale, and unavailable presentations.

## Verification

Component tests cover hierarchy, scaled services, empty state, and every search
field.

## Done when

All containers are readable in the expected hierarchy and search never hides a
matching child by dropping its parent.
