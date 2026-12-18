---
id: WR-T021
feature: 008-workspace-redesign
requirements: [WR-FR-011]
acceptance: [WR-AC-011]
depends_on: [WR-T020]
parallel: false
status: done
---

# Expose network addresses and verified membership

[Task index](README.md) · [Requirements](../spec.md) · References [08](<../../../../references/Storefront network details and containers-8.png>)

## Outcome

Network details show available subnets, gateways and attached containers without guessing identity.

## Expected changes

Extend normalized inspection with multiple IP ranges and endpoint addresses. Resolve links by exact container ID. Inspect on selection and reject late results. Preserve existing deletion ownership checks.

**Files or modules**

- `src/domain/resources.rs`
- `src/docker/bollard.rs`
- `src/sync.rs`
- `src/app/network_view.rs`

## Verification

WR-AC-011 — Cover dual-stack ranges, absent gateways, unknown owners, rapid network switches and a real isolated network attachment. Re-run project deletion ownership tests.

## Done when

Addresses match Engine inspection and ambiguous endpoints never open an unrelated container. Record the focused checks and results in [evidence](../evidence.md#wr-t021) or the linked change.
