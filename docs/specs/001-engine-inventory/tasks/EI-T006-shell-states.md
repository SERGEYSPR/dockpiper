---
id: EI-T006
feature: 001-engine-inventory
requirements: [EI-FR-001, EI-FR-004, EI-FR-013]
acceptance: [EI-AC-001, EI-AC-006, EI-AC-008]
depends_on: [EI-T004]
parallel: true
status: in-progress
---

# Render connection, inventory, and refresh states

## Outcome

The root UI clearly represents loading, connected, stale, reconnecting,
permission, unsupported, and unavailable states with an idempotent refresh.

## Expected changes

- Wire normalized connection/snapshot state into the root Relm4 component.
- Add Containers, Images, and Volumes read-only placeholders and counts.
- Add manual refresh with in-flight disabling.
- Preserve last data under a visible stale banner.

## Verification

- Component tests with mock connection and freshness transitions.
- Keyboard smoke test for navigation and refresh.
- Disconnected launch smoke test.

## Done when

The shell never terminates for a normal daemon error and communicates whether
displayed data is authoritative.

## Evidence

- The Relm4 shell renders connection state, per-category counts/freshness, and
  a deduplicated manual refresh action from normalized store updates.
- `cargo check --features ui` passes. Keyboard and graphical-session smoke
  verification remain pending.
