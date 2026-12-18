---
id: WR-T039
feature: 008-workspace-redesign
requirements: [WX-FR-039]
acceptance: [WX-AC-039]
depends_on: [WR-T026]
parallel: false
status: done
---

# Export selected logs on explicit request

[Task index](extensions.md) · [Requirements](../extensions.md) · References [03](<../../../../references/Storefront compose project logs-3.png>)

Approved for this release under the [extension contract](../contracts/extensions.md).

## Outcome

A user can save a clearly described selection of log records separately from diagnostics.

## Expected changes

Specify filtered versus retained data, truncation notices, explicit destination and sensitive-content warning. Keep diagnostic export unchanged.

**Files or modules**

- `src/app/inspection_view.rs`
- `src/app/project_view.rs`
- `src/domain/logs.rs`

## Verification

WX-AC-039 — Test cancel, denied write, eviction and mixed streams. Compare the saved selection and verify diagnostic output excludes it.

## Done when

Only the explicitly selected records reach the chosen file. Record the focused checks and results in [evidence](../evidence.md#wr-t039) or the linked change.
