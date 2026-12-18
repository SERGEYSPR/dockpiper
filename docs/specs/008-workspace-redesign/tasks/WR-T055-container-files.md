---
id: WR-T055
feature: 008-workspace-redesign
requirements: [WX-FR-055]
acceptance: [WX-AC-055]
depends_on: [WR-T015]
parallel: false
status: done
---

# Browse a container filesystem read-only

[Task index](extensions.md) · [Requirements](../extensions.md) · References [06](<../../../../references/Live container metrics for api-1-6.png>)

Approved for this release under the [extension contract](../contracts/extensions.md).

## Outcome

A user can inspect a bounded directory listing for one selected container.

## Expected changes

Define a read-only Engine-backed contract, path and link semantics, preview limits, denied access and cancellation. Exclude edits.

**Files or modules**

- `src/app/inspection_view.rs`
- `src/docker/gateway.rs`
- `src/sync.rs`

## Verification

WX-AC-055 — Check missing, binary, oversized and inaccessible files and a selection change mid-read.

## Done when

Late file data cannot appear under a different container and no file writes occur. Record the focused checks and results in [evidence](../evidence.md#wr-t055) or the linked change.
