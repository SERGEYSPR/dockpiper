---
id: CI-T001
feature: 004-container-inspection
requirements: [CI-FR-001, CI-FR-002, CI-FR-003, CI-FR-004, CI-FR-011]
acceptance: [CI-AC-001, CI-AC-006]
depends_on: [EI-T007, WM-T003]
parallel: false
status: implemented
---

# Implement selected-container inspect details

## Outcome

Selecting a workload loads normalized details, supports explicit environment
reveal and searchable raw JSON, and rejects late results from old selections.

## Expected changes

- Extend gateway with inspect.
- Normalize documented detail fields and missing values.
- Create generation-owned details component and overview sections.
- Add explicit environment reveal and raw JSON search/copy.

## Verification

Inspect fixtures, missing fields, rapid selection race, and component rendering.

## Done when

CI-AC-001 and inspect portion of CI-AC-006 pass without main-thread I/O.

Implementation note: normalized inspect details, concealed environment values,
selectable filtered raw JSON, and selection generations are implemented.
