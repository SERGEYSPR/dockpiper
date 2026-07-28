---
id: HR-T001
feature: 007-hardening-release
requirements: [HR-FR-001, HR-FR-002, HR-FR-003, HR-FR-004, HR-NFR-001]
acceptance: [HR-AC-001, HR-AC-002, HR-AC-003]
depends_on: [EI-T007, WM-T007, PD-T007, CI-T005, IM-T004, VM-T004]
parallel: false
status: planned
---

# Unify errors, stale state, and safe diagnostics

## Outcome

All features present normalized object/batch/connection failures consistently,
and an allow-listed local diagnostic report contains useful non-sensitive data.

## Expected changes

- Implement shared `UserError` presentation policy.
- Audit stale/disconnected mutation disabling.
- Build diagnostics view/export from approved fields only.
- Include project deletion phases without inspect/log/environment content.

## Verification

Cross-feature error matrix, daemon interruption, redaction corpus, and long-run
task/memory checks.

## Done when

HR-AC-001 through HR-AC-003 pass.

