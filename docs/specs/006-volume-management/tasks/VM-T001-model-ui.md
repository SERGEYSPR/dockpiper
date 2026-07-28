---
id: VM-T001
feature: 006-volume-management
requirements: [VM-FR-001]
acceptance: []
depends_on: [EI-T007]
parallel: false
status: planned
---

# Implement named-volume list and details

## Outcome

All Engine-reported named volumes render by exact name with available metadata,
stable sorting, loading/error states, and details.

## Expected changes

- Implement volume view and inspect gateway extension.
- Build list/search/details components.
- Handle missing created time, driver options, scope, and status.

## Verification

Model and component fixtures for standard and incomplete metadata.

## Done when

Named volumes are visible without interpreting bind mounts as Engine volumes.

