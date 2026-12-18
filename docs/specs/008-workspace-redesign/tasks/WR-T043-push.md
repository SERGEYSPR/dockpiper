---
id: WR-T043
feature: 008-workspace-redesign
requirements: [WX-FR-043]
acceptance: [WX-AC-043]
depends_on: [WR-T041]
parallel: false
status: done
---

# Push an exact image reference

[Task index](extensions.md) · [Requirements](../extensions.md) · References [04](<../../../../references/Images workspace with open action menu-4.png>)

Approved for this release under the [extension contract](../contracts/extensions.md).

## Outcome

A user can explicitly publish one chosen tag to a reviewed registry destination.

## Expected changes

Show source ID, repository and destination before upload. Handle credentials, progress, errors and cancellation using the approved registry contract.

**Files or modules**

- `src/app/image_view.rs`
- `src/docker/gateway.rs`
- `src/sync.rs`

## Verification

WX-AC-043 — Use a disposable local registry. Check cancellation before confirmation, rejected credentials and destination digest after success.

## Done when

No upload occurs without confirmation and partial results are visible. Record the focused checks and results in [evidence](../evidence.md#wr-t043) or the linked change.
