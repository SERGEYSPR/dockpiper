---
id: WM-T001
feature: 002-workload-management
requirements: [WM-FR-001, WM-FR-002, WM-FR-003, WM-FR-004, WM-FR-005, WM-NFR-004]
acceptance: [WM-AC-001, WM-AC-002, WM-AC-003]
depends_on: [EI-T007]
parallel: false
status: implemented
---

# Implement pure workload classification

## Outcome

Every normalized container is deterministically classified exactly once under
an exact Compose project key or Standalone.

## Expected changes

- Add label constants, exact project/service types, and classifier.
- Retain full container labels and unknown-service members.
- Add deterministic project/member sorting.
- Cover scaled, one-off, stopped-only, missing, empty, and case edge cases.

## Verification

Run table-driven classifier tests and complete-tree snapshot tests.

## Done when

WM-AC-001 through WM-AC-003 pass without GTK or gateway dependencies.
