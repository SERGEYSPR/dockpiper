# Specification Checklist 001: Engine Inventory

- [x] User value and read-only scope are explicit.
- [x] Local endpoint precedence is deterministic.
- [x] Unsupported endpoint behavior prevents silent fallback.
- [x] Running and stopped containers are required.
- [x] Partial inventory failure behavior is specified.
- [x] Initial synchronization, external changes, and reconnection are covered.
- [x] Main-thread and cancellation constraints are measurable.
- [x] Permission behavior forbids elevation.
- [x] Unknown future Engine states have fallback behavior.
- [x] Every functional requirement maps to at least one acceptance scenario or
  task verification.
- [x] No implementation-only detail appears as user-visible behavior.

Result: Passed for task decomposition.

