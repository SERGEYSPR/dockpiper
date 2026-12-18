---
id: WR-T052
feature: 008-workspace-redesign
requirements: [WX-FR-052]
acceptance: [WX-AC-052]
depends_on: [WR-T021]
parallel: false
status: done
---

# Manage a container network attachment

[Task index](extensions.md) · [Requirements](../extensions.md) · References [08](<../../../../references/Storefront network details and containers-8.png>)

Approved for this release under the [extension contract](../contracts/extensions.md).

## Outcome

A user can connect or disconnect a specific container after reviewing the network and target.

## Expected changes

Define allowed networks and states, explicit confirmation for disruption and exact-ID operations. Refresh both sides and preserve independent project cleanup rules.

**Files or modules**

- `src/app/network_view.rs`
- `src/docker/gateway.rs`
- `src/sync.rs`

## Verification

WX-AC-052 — Exercise concurrent changes and failed connections on isolated resources. Verify no unrelated attachment changed.

## Done when

Both resource views reflect the authoritative attachment state. Record the focused checks and results in [evidence](../evidence.md#wr-t052) or the linked change.
