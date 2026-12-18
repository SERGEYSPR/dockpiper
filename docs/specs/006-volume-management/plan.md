# Implementation Plan 006: Volume Management

## Summary

Project named-volume usage from normalized container mounts, render volume
metadata and attachments, and implement exact confirmed non-forced removal for
unused volumes.

## Constitution check

- Least capability: list, inspect, single unused removal.
- Data preservation: explicit warning and no project cascade.
- No force/prune: excluded in gateway and UI.
- Domain boundary: usage join independent of GTK/Bollard.

## Source boundaries

```text
src/domain/volumes.rs
src/domain/resources.rs
src/docker/gateway.rs
src/docker/bollard.rs
src/sync.rs
src/app/volume_view.rs
src/app/shell.rs
src/app/mod.rs
tests/volume_management.rs
```

## Flow

Join exact named-volume mount sources from all containers to Engine volume
summaries. Selection shows metadata and destinations. An unused volume can
produce an immutable exact-name confirmation target. After non-forced removal
or conflict, refresh volumes and containers.

## Test strategy

- Usage projection with running/stopped containers and bind mounts.
- Missing optional metadata.
- Confirmation and eligibility component tests.
- Conflict race and not-found adapter tests.
- Real Engine fixture with used and unused named volumes.
