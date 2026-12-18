# Implementation Evidence 002: Workload Management

Recorded: 2026-07-29

## Implemented scope

- Exact Compose grouping by `com.docker.compose.project`; missing or empty
  labels remain in Standalone. Missing service metadata displays as `Unknown
  service`.
- Deterministic project and member ordering, project state/count derivation,
  and conservative lifecycle eligibility in a GTK-independent domain module.
- Search across project, service, name, image, full ID, and short ID, with
  stable project expansion, container selection, and scroll restoration across
  inventory replacement.
- Start, stop, and non-forced individual removal through full container IDs.
  Removal has an exact-name/short-ID confirmation and preserves volumes.
- Bounded-concurrency project start/stop, one result per immutable target, and
  authoritative container refresh after every action.
- Fresh-inventory and in-flight guards prevent controls from acting on stale,
  unavailable, transitioning, or already-active targets.

## Automated evidence

The following passed on this host:

```text
cargo fmt --check
cargo check --features ui
cargo clippy --all-targets -- -D warnings
cargo test
RUN_DOCKER_INTEGRATION=1 cargo test --test engine_inventory -- --nocapture
```

The suite includes pure classifier/search/eligibility tests, event/reconnect
tests, and a bounded batch test proving ordered target results and explicit
partial failure. The opt-in Engine inventory test only reads existing Docker
state; it does not create, start, stop, or remove resources.

## Original feature acceptance still open

- Complete real-desktop keyboard and assistive-technology checks for accessible
  names, selection, expansion, focus, and scroll continuity.
- Run an opt-in unique-label Engine lifecycle fixture that creates its own
  disposable standalone and Compose containers, verifies start/stop/non-forced
  removal and group partial failure, then removes only its exact resources.
- Verify external Docker events preserve an active search and selected expanded
  workload in a graphical session.

These are evidence gaps; no Docker permission, daemon, or host configuration
changes were made.

## Docker Desktop-inspired redesign evidence

Recorded: 2026-09-15

### Implemented scope

- Added a native libadwaita shell with an active Containers destination,
  compact connection state, refresh, search, and a persistent content stack.
- Replaced card-like workload rendering with one keyed, aligned hierarchy of
  Compose project rows, standalone rows, and expandable Compose child rows.
- Preserved exact project/container keys, remembered expansion independent of
  search-visible expansion, full-ID action requests, and inspection activation
  from container names.
- Kept project start, stop, and confirmed deletion reachable while collapsed;
  moved destructive confirmation to modal `adw::MessageDialog` instances.
- Added theme-derived styling, semantic status dots, accessible row/action
  names and hierarchy states, and width-driven hiding of ID, ports, then image
  while retaining Name, Status, and Actions.

### Automated evidence

The following passed on this host after the redesign:

```text
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test                       # 34 tests passed
cargo build
git diff --check
```

The test suite includes unified top-level project/standalone ordering and
search-revealed child behavior without mutation of remembered expansion.

### Graphical evidence

An isolated Xvfb and D-Bus graphical session exercised the built application
against the existing read-only inventory:

- the shell and unified workload table rendered without GTK/CSS warnings;
- expanding `vk-monitoring` revealed its `clickhouse` child in the shared
  columns;
- opening the project-delete dialog showed the exact container/network plan
  and preservation warning;
- cancelling the dialog left `vk-monitoring-clickhouse` running and healthy.

No Docker lifecycle or deletion operation was confirmed, and the user's
already-running desktop application process was not restarted or changed.

### Remaining acceptance evidence

- Verify a true light-theme desktop session; the isolated host session
  continued to resolve the dark appearance when light was requested.
- Complete keyboard-only and assistive-technology inspection on the real
  desktop session, including focus continuity after an external refresh.
- Run the separately authorized disposable Engine lifecycle fixture for exact
  start, stop, non-forced removal, project deletion, and partial failure.

These remaining items keep WM-T012 and WM-T007 open; they do not block the
implemented presentation from building or running.

## WR-T010

2026-12-15, working tree based on `55749b1`. See [workspace acceptance](../008-workspace-redesign/evidence.md#wr-t010)
for replay steps, synthetic GTK captures and the separate WR-T009 Engine run.

1. WM-AC-001–003 and 008. Seven workload tests covered exact classification,
   missing service, stopped groups, ordering, filtering and expansion. GTK
   showed eight unique rows in both layouts and retained the two stopped
   matches across grouping changes. Service and full ID are in the name
   tooltip and accessible description. Project state is available on the count.
2. WM-AC-004–006 and 009. WR-T009 exercised mixed start and stop, cancellation,
   exact removal and partial network cleanup on isolated resources. Ordered
   partial lifecycle results and error feedback passed library tests. The
   partial group start check used a test gateway. Project Services and Back
   remain scheduled for WR-T023.
3. WM-AC-007 and 010. A synthetic registry event refreshed the inventory
   while the storefront filter and menu focus remained intact. The scrolled
   keyboard test covered Stop focus, removal and inspection of the nearest
   surviving row. Light and dark at 640 pixels kept row controls visible.
   Xvfb keyboard checks do not establish screen-reader behavior on a desktop.
