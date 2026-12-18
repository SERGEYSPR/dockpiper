---
id: WR-T024
feature: 008-workspace-redesign
requirements: [WR-FR-013]
acceptance: [WR-AC-013]
depends_on: [WR-T014, WR-T021, WR-T023]
parallel: false
status: done
---

# Connect project Networks and Volumes tabs

[Task index](README.md) · [Requirements](../spec.md) · References [03](<../../../../references/Storefront compose project logs-3.png>), [05](<../../../../references/Storefront_pgdata volume details-5.png>), [08](<../../../../references/Storefront network details and containers-8.png>)

## Outcome

A project shows related resources and distinguishes attachment from ownership.

## Expected changes

Join the full project membership to named mounts and network attachments. Show verified links, shared resources and unresolved references. Use existing deletion rules exclusively for ownership.

**Files or modules**

- `src/app/project_view.rs`
- `src/domain/workloads.rs`
- `src/domain/volumes.rs`
- `src/domain/resources.rs`

## Verification

WR-AC-013 — Use two projects sharing an external network and named volume. Include an unlabelled network and a bind mount. Navigate both ways and compare the project deletion preview.

## Done when

The tab shows real relationships and shared or unrelated resources acquire no new removal eligibility. Record the focused checks and results in [evidence](../evidence.md#wr-t024) or the linked change.
