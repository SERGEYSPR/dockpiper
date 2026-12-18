---
id: WR-T051
feature: 008-workspace-redesign
requirements: [WX-FR-051]
acceptance: [WX-AC-051]
depends_on: [WR-T021]
parallel: false
status: done
---

# Create a local network

[Task index](extensions.md) · [Requirements](../extensions.md) · References [08](<../../../../references/Storefront network details and containers-8.png>)

Approved for this release under the [extension contract](../contracts/extensions.md).

## Outcome

A validated network draft produces an identifiable local network.

## Expected changes

Specify supported drivers, IP ranges and gateway validation. Expose creation and refresh by returned ID without assigning project ownership implicitly.

**Files or modules**

- `src/app/network_view.rs`
- `src/docker/gateway.rs`
- `src/sync.rs`

## Verification

WX-AC-051 — Test invalid ranges, overlap, name conflicts and isolated network creation.

## Done when

Only the requested network is created and appears by exact ID. Record the focused checks and results in [evidence](../evidence.md#wr-t051) or the linked change.
