# Evidence 004: Container Inspection

## Implemented behavior

- Selected container observations use an immutable container ID plus a local
  selection generation. Late detail, log, and stats messages are discarded.
- Selecting a workload opens a dedicated details page. Its Overview, Logs,
  Stats, and Inspect tabs keep the workload list out of view; the Back action
  returns to the list and cancels the selected container's observation work.
- The inspection page and all four tab widgets are persistent for the current
  selection. Incoming inspect, log, and statistics updates change labels and
  text buffers in place rather than recreating the scroll owners.
- The Docker Engine gateway normalizes inspect data, exposes an explicitly
  revealed environment view, and keeps raw inspect JSON only in the details UI.
- Historical logs preserve stdout/stderr where Docker provides channels. The
  in-memory display is bounded to 2,000 records and 1 MiB; evictions are shown.
- Only the selected running container starts stats collection. Updates are
  limited to two per second and missing values stay unavailable.
- Replacing selection, reconnecting, disconnecting, or closing the application
  cancels the associated observation channel.

## Automated validation

`cargo fmt --check`, `cargo check --features ui`, `cargo clippy --all-targets -- -D warnings`,
and `cargo test` pass after implementation. Unit coverage includes
environment separation, bounded log eviction, CPU delta missing-data behavior,
and selection-generation distinction.

## Viewport continuity regression

Recorded: 2026-09-15

An isolated Xvfb/D-Bus session opened the running
`k3d-paypal-onboarding-server-0` container and waited through multiple live
statistics delivery intervals after positioning each affected viewport:

- Overview remained at the same deep Labels/Environment position.
- Logs remained on the same historical log lines.
- Inspect remained at the same raw JSON offset.
- Stats remained selected while CPU and memory values changed in place.

The graphical checks used only inspection and scrolling. No Docker action or
resource mutation was requested, and the isolated application was closed after
the checks.

## Remaining acceptance evidence

The graphical real-Engine scenarios remain manual: inspect a running and a
stopped container, follow a running log, verify a visible eviction notice after
a long log, and switch rapidly between two containers while stats are active.
