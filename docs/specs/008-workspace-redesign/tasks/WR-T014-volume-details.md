---
id: WR-T014
feature: 008-workspace-redesign
requirements: [WR-FR-007]
acceptance: [WR-AC-007]
depends_on: [WR-T013]
parallel: false
status: done
---

# Display attachments and protect volume removal

[Task index](README.md) · [Requirements](../spec.md) · References [05](<../../../../references/Storefront_pgdata volume details-5.png>)

## Outcome

Volume details explain all current attachments and protect data with exact-name confirmation.

## Expected changes

Show aligned metadata, copyable mount path and Inspect fields. Join container ID to project and state, render destination and access, and move Remove into the detail menu. Retain the permanent-loss warning.

**Files or modules**

- `src/app/volume_view.rs`
- `src/domain/volumes.rs`
- `tests/volume_management.rs`

## Verification

WR-AC-007 — Test stopped and read-only mounts, bind mounts, wrong confirmation text and a new attachment during deletion. Exercise non-forced removal on an isolated unused named volume.

## Done when

Usage includes stopped consumers, bind mounts never become volume targets and conflicts retain the volume. Record the focused checks and results in [evidence](../evidence.md#wr-t014) or the linked change.
