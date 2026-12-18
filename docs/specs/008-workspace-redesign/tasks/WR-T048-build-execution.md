---
id: WR-T048
feature: 008-workspace-redesign
requirements: [WX-FR-048]
acceptance: [WX-AC-048]
depends_on: [WR-T047]
parallel: false
status: done
---

# Start and repeat builds

[Task index](extensions.md) · [Requirements](../extensions.md) · References [07](<../../../../references/Dockyard Builds_ storefront-api success-7.png>)

Approved for this release under the [extension contract](../contracts/extensions.md).

## Outcome

The user can review build inputs and observe an explicitly requested build or rebuild.

## Expected changes

Define context selection, exclusions, platform, secret handling and cancellation. Require reviewed inputs for rebuild. Persist only approved metadata.

**Files or modules**

- `src/app/build_view.rs`
- `src/docker/gateway.rs`
- `src/sync.rs`

## Verification

WX-AC-048 — Use a disposable context. Check excluded files, failed steps, cancellation and successful image inventory refresh.

## Done when

The correct context and platform are used and canceled or failed attempts remain identifiable. Record the focused checks and results in [evidence](../evidence.md#wr-t048) or the linked change.
