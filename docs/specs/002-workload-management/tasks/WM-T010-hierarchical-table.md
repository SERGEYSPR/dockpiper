---
id: WM-T010
feature: 002-workload-management
requirements: [WM-FR-003, WM-FR-004, WM-FR-005, WM-FR-006, WM-FR-012, WM-FR-013, WM-FR-015, WM-FR-016, WM-FR-017, WM-FR-019, WM-FR-020, WM-NFR-006]
acceptance: [WM-AC-001, WM-AC-002, WM-AC-003, WM-AC-007, WM-AC-008]
depends_on: [WM-T009]
parallel: false
status: implemented; external-refresh continuity smoke pending
---

# Build the persistent hierarchical workload table

## Outcome

Projects and standalone containers share one aligned top-level list; Compose
members appear only as persistent, expandable child rows.

## Expected changes

- Add a stable presentation projection and keyed GTK row reconciliation.
- Render Name, Container ID, Image, Port(s), Status, and Actions columns.
- Preserve project expansion, container selection, focus, and visible position.
- Keep remembered expansion separate from search-visible expansion.
- Open inspection from container-name activation.

## Verification

Test identity, ordering, classification, expansion, filtering, long values,
refresh continuity, row disappearance, and container inspection activation.

## Done when

Every container appears exactly once in the approved hierarchy and unrelated
refreshes do not rebuild or destabilize surviving interactive rows.
