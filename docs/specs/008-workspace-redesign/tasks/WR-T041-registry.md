---
id: WR-T041
feature: 008-workspace-redesign
requirements: [WX-FR-041]
acceptance: [WX-AC-041]
depends_on: [WR-T012]
parallel: false
status: done
---

# Browse a registry and pull an image

[Task index](extensions.md) · [Requirements](../extensions.md) · References [04](<../../../../references/Images workspace with open action menu-4.png>)

Approved for this release under the [extension contract](../contracts/extensions.md).

## Outcome

A user can choose a supported registry reference and follow a pull into local inventory.

## Expected changes

Define supported registries and authentication scope, then add a registry tab, exact-reference confirmation, progress, cancellation and refreshed local identity.

**Files or modules**

- `src/app/image_view.rs`
- `src/docker/gateway.rs`
- `src/docker/bollard.rs`
- `src/sync.rs`

## Verification

WX-AC-041 — Test missing tags, authentication failure, cancellation and a completed pull against a disposable test registry.

## Done when

Only the requested reference is pulled and credentials stay out of diagnostics. Record the focused checks and results in [evidence](../evidence.md#wr-t041) or the linked change.
