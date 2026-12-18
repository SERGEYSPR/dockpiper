---
id: WR-T050
feature: 008-workspace-redesign
requirements: [WX-FR-050]
acceptance: [WX-AC-050]
depends_on: [WR-T014]
parallel: false
status: done
---

# Browse and export volume contents

[Task index](extensions.md) · [Requirements](../extensions.md) · References [05](<../../../../references/Storefront_pgdata volume details-5.png>)

Approved for this release under the [extension contract](../contracts/extensions.md).

## Outcome

An explicitly authorized volume supports read-only browsing and a controlled export.

## Expected changes

Establish an approved read-only access mechanism before adding Files and Export. Define path boundaries, size limits, destination conflict policy and partial-file cleanup. Never read arbitrary host mount paths.

**Files or modules**

- `src/app/volume_view.rs`
- `src/docker/gateway.rs`
- `src/sync.rs`

## Verification

WX-AC-050 — Exercise traversal attempts, symlinks, permission errors, large entries and canceled exports using isolated content.

## Done when

Only selected volume data is readable and the source remains unchanged. Record the focused checks and results in [evidence](../evidence.md#wr-t050) or the linked change.
