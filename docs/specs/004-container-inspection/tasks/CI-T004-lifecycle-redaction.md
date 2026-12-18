---
id: CI-T004
feature: 004-container-inspection
requirements: [CI-FR-010, CI-FR-011, CI-FR-012, CI-NFR-003]
acceptance: [CI-AC-006, CI-AC-007]
depends_on: [CI-T002, CI-T003]
parallel: false
status: implemented
---

# Unify observability lifecycle and sensitive-data redaction

## Outcome

Inspect, logs, and stats share one selection lifecycle, and automatic logs or
diagnostics cannot include protected container data.

## Expected changes

- Centralize selection generation and cancellation ownership.
- Add structured tracing fields with safe identifiers only.
- Add diagnostic allow-list projection hooks.
- Test shutdown with all streams active.

## Verification

Rapid selection, disconnect, close, shutdown, and sensitive fixture redaction.

## Done when

CI-AC-006 and CI-AC-007 pass with no orphan tasks.

Implementation note: selection generations discard late messages, a new
selection cancels the preceding observer, reconnect and shutdown cancel the
session observer, and automatic diagnostics have no inspect/log/environment
export path.
