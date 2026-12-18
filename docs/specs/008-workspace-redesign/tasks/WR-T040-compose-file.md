---
id: WR-T040
feature: 008-workspace-redesign
requirements: [WX-FR-040]
acceptance: [WX-AC-040]
depends_on: [WR-T023]
parallel: false
status: done
---

# Show a user-authorized Compose file

[Task index](extensions.md) · [Requirements](../extensions.md) · References [03](<../../../../references/Storefront compose project logs-3.png>)

Approved for this release under the [extension contract](../contracts/extensions.md).

## Outcome

A project can display an explicitly selected local file read-only with a clear source indicator.

## Expected changes

Define explicit file selection, limits and failure handling. Treat label paths as hints only. Exclude execution, interpolation and editing.

**Files or modules**

- `src/app/project_view.rs`
- `src/app/compose_file.rs`
- `src/app/mod.rs`

## Verification

WX-AC-040 — Check missing paths, misleading labels, a large file and a canceled picker. Verify no file opens from labels alone.

## Done when

Only user-selected content is displayed and no project operation runs. Record the focused checks and results in [evidence](../evidence.md#wr-t040) or the linked change.
