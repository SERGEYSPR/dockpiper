---
id: WR-T047
feature: 008-workspace-redesign
requirements: [WX-FR-047]
acceptance: [WX-AC-047]
depends_on: [WR-T013, WR-T017]
parallel: false
status: done
---

# List and inspect completed builds

[Task index](extensions.md) · [Requirements](../extensions.md) · References [07](<../../../../references/Dockyard Builds_ storefront-api success-7.png>)

Approved for this release under the [extension contract](../contracts/extensions.md).

## Outcome

A user can search available build records and examine steps, timings, cache status and logs.

## Expected changes

First establish an approved source with stable build IDs, retention and output policy. Reuse the split layout and console. Show failed steps and unavailable history explicitly.

**Files or modules**

- `src/docker/gateway.rs`
- `src/domain/`
- `src/app/build_view.rs`

## Verification

WX-AC-047 — Test repeated tags, cached steps, failed builds, unavailable providers and missing output with recorded provider fixtures.

## Done when

Build history comes from verified records and image timestamps never masquerade as builds. Record the focused checks and results in [evidence](../evidence.md#wr-t047) or the linked change.
