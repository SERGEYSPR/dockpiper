---
id: WR-T046
feature: 008-workspace-redesign
requirements: [WX-FR-046]
acceptance: [WX-AC-046]
depends_on: [WR-T045]
parallel: false
status: done
---

# Create and start a container through the Engine

[Task index](extensions.md) · [Requirements](../extensions.md) · References [01](<../../../../references/Dockyard Container Management Dashboard-1.png>), [04](<../../../../references/Images workspace with open action menu-4.png>), [09](<../../../../references/Dockyard run container form-9.png>)

Approved for this release under the [extension contract](../contracts/extensions.md).

## Outcome

A confirmed draft creates one container and reports start failure separately from creation failure.

## Expected changes

Map validated fields directly to Engine requests. Enable entry points, prevent duplicate submissions and preserve the created ID for recovery. Never execute preview text.

**Files or modules**

- `src/docker/bollard.rs`
- `src/sync.rs`
- `src/app/run_view.rs`
- `src/app/mod.rs`

## Verification

WX-AC-046 — Use disposable fixtures to exercise success, a name conflict, failure after creation and repeated submit. Check refreshed state and retained input.

## Done when

A retry after failed start cannot silently create a duplicate. Record the focused checks and results in [evidence](../evidence.md#wr-t046) or the linked change.
