---
id: HR-T006
feature: 007-hardening-release
requirements: [HR-FR-001, HR-FR-002, HR-FR-003, HR-FR-004, HR-FR-005, HR-FR-006, HR-FR-007, HR-FR-008, HR-FR-009, HR-FR-010, HR-NFR-001, HR-NFR-002, HR-NFR-003, HR-NFR-004]
acceptance: [HR-AC-001, HR-AC-002, HR-AC-003, HR-AC-004, HR-AC-005, HR-AC-006, HR-AC-007, PA-001, PA-002, PA-003, PA-004, PA-005, PA-006]
depends_on: [HR-T004, HR-T005]
parallel: false
status: planned
---

# Run product acceptance and release convergence

## Outcome

Specifications, ADRs, plans, contracts, tasks, code, tests, packages, and user
documentation agree, with complete requirement evidence.

## Expected changes

- Build the final requirement-to-task-to-test evidence matrix.
- Run all product and feature acceptance scenarios.
- Run format, clippy, unit, adapter, integration, GUI, and package checks.
- Verify exact feature/exclusion documentation and dependency licenses.
- Resolve every convergence finding at its owning artifact.

## Done when

HR-AC-007 and PA-001 through PA-006 pass, no known traceability gap remains,
and roadmap R7 can be marked done.

