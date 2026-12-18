---
id: WR-T012
feature: 008-workspace-redesign
requirements: [WR-FR-006]
acceptance: [WR-AC-006]
depends_on: [WR-T011]
parallel: false
status: done
---

# Organize image details and removal feedback

[Task index](README.md) · [Requirements](../spec.md) · References [04](<../../../../references/Images workspace with open action menu-4.png>)

## Outcome

The selected image exposes all references and metadata and confirms the exact removal target.

## Expected changes

Build a breadcrumb detail header, copyable ID, tags and digests, platform, ports, labels and linked consumers. Reuse removal preflight and distinguish untag from deletion. Preserve the list on return.

**Files or modules**

- `src/app/image_view.rs`
- `src/app/mod.rs`
- `tests/image_management.rs`

## Verification

WR-AC-006 — Inspect a multi-tag fixture and an unused image. Verify cancellation, concurrent use and separate untag/delete outcomes on disposable Engine resources. Follow a container link and return.

## Done when

The visible identity, submitted reference and Engine result match, including conflict cases. Record the focused checks and results in [evidence](../evidence.md#wr-t012) or the linked change.
