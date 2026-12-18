---
id: WR-T049
feature: 008-workspace-redesign
requirements: [WX-FR-049]
acceptance: [WX-AC-049]
depends_on: [WR-T014]
parallel: false
status: done
---

# Create a named volume

[Task index](extensions.md) · [Requirements](../extensions.md) · References [05](<../../../../references/Storefront_pgdata volume details-5.png>)

Approved for this release under the [extension contract](../contracts/extensions.md).

## Outcome

A user can submit a validated volume name and inspect the resulting volume.

## Expected changes

Define allowed drivers and options, handle pre-existing names and refresh selection by exact name.

**Files or modules**

- `src/app/volume_view.rs`
- `src/docker/gateway.rs`
- `src/sync.rs`

## Verification

WX-AC-049 — Test invalid and duplicate names and creation of a uniquely labeled disposable volume.

## Done when

An existing volume is never misreported as newly created. Record the focused checks and results in [evidence](../evidence.md#wr-t049) or the linked change.
