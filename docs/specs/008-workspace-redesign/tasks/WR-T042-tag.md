---
id: WR-T042
feature: 008-workspace-redesign
requirements: [WX-FR-042]
acceptance: [WX-AC-042]
depends_on: [WR-T012]
parallel: false
status: done
---

# Tag a local image

[Task index](extensions.md) · [Requirements](../extensions.md) · References [04](<../../../../references/Images workspace with open action menu-4.png>)

Approved for this release under the [extension contract](../contracts/extensions.md).

## Outcome

An image can gain a validated repository tag without losing its immutable identity.

## Expected changes

Define tag validation, handling of existing targets and preflight. Refresh tags by ID after the operation.

**Files or modules**

- `src/app/image_view.rs`
- `src/docker/gateway.rs`
- `src/docker/bollard.rs`
- `src/docker/registry.rs`
- `src/sync.rs`

## Verification

WX-AC-042 — Exercise invalid, conflicting and new tags on an isolated image.

## Done when

The tag resolves to the intended ID with no silent overwrite. Record the focused checks and results in [evidence](../evidence.md#wr-t042) or the linked change.
