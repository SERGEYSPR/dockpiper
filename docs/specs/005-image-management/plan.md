# Implementation Plan 005: Image Management

## Summary

Extend the read-only image inventory with on-demand inspection, container usage
projection, an images component, and confirmed non-forced single-image removal.

## Constitution check

- Least capability: single-image inspect/remove only.
- Explicit destructive scope: confirmation by exact ID/tag.
- No force/prune: gateway contract excludes them.
- Tests with feature: unit, mock conflict, and real Engine fixture.

## Source boundaries

```text
src/domain/images.rs
src/docker/image_actions.rs
src/features/images/component.rs
src/features/images/details.rs
src/features/images/remove_dialog.rs
```

## Flow

Join image summaries to container summaries by authoritative image IDs and
available references. Selection triggers inspect. Removal captures exact target,
confirms, calls non-forced gateway operation, renders each response record, and
refreshes images and containers.

## Test strategy

- Multi-tag and dangling model tests.
- Running/stopped reference projection.
- Confirmation and action eligibility component tests.
- Mock response tests for untag/delete/conflict/not-found.
- Real Engine removal fixture using unique test images.

