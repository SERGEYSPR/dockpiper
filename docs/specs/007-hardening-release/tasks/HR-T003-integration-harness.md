---
id: HR-T003
feature: 007-hardening-release
requirements: [HR-FR-008, HR-NFR-003]
acceptance: [HR-AC-005]
depends_on: [EI-T007, WM-T007, PD-T007, CI-T005, IM-T004, VM-T004]
parallel: true
status: planned
---

# Consolidate the isolated Docker integration harness

## Outcome

One harness provisions uniquely labelled standalone and Compose fixtures,
validates exact cleanup targets, and proves unrelated Docker state is unchanged.

## Expected changes

- Add unique run identity and exact fixture registry.
- Cover rootful/rootless-compatible resource setup.
- Centralize cleanup by exact ID and fixture label.
- Add pre/post unrelated-resource assertions and leftover reporting.
- Prohibit prune in scripts and tests.

## Verification

Seed unrelated containers, images, volumes, and networks; run the full suite;
compare exact IDs afterward.

## Done when

HR-AC-005 passes repeatedly, including after an intentionally interrupted run.

