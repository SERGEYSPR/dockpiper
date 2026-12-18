# Reference map and baseline

The ten local PNGs are the visual source. Their suffixes identify the screens.
The initial design review used the GTK application with synthetic Unix-socket
responses on a virtual X11 display. At 1586 × 992 the content boundary moved
from about 520 px on Containers to 355 px on Volumes. A shorter socket brought
Containers to about 380 px. The artwork keeps it near 287 px. Reproduce this
baseline in WR-T002 before comparing changes. The captures establish layout only.

| Reference | Direct implementation tasks | Approved extensions |
| --- | --- | --- |
| [01](<../../../references/Dockyard Container Management Dashboard-1.png>) Dockyard Container Management Dashboard | [WR-T002](tasks/WR-T002-fixtures.md), [WR-T003](tasks/WR-T003-style.md), [WR-T004](tasks/WR-T004-shell.md), [WR-T005](tasks/WR-T005-routes.md), [WR-T006](tasks/WR-T006-feedback.md), [WR-T007](tasks/WR-T007-grouping.md), [WR-T008](tasks/WR-T008-table.md), [WR-T009](tasks/WR-T009-actions.md), [WR-T010](tasks/WR-T010-containers-check.md), [WR-T023](tasks/WR-T023-project.md), [WR-T032](tasks/WR-T032-search.md) | [WR-T036](tasks/WR-T036-row-metrics.md), [WR-T037](tasks/WR-T037-selection.md), [WR-T045](tasks/WR-T045-run-form.md), [WR-T046](tasks/WR-T046-run-submit.md) |
| [02](<../../../references/Docker Engine Connection Settings-2.png>) Docker Engine Connection Settings | [WR-T003](tasks/WR-T003-style.md), [WR-T004](tasks/WR-T004-shell.md), [WR-T022](tasks/WR-T022-connection.md), [WR-T030](tasks/WR-T030-local-settings.md), [WR-T031](tasks/WR-T031-appearance.md), [WR-T032](tasks/WR-T032-search.md) | [WR-T053](tasks/WR-T053-remote.md), [WR-T054](tasks/WR-T054-terminal.md) |
| [03](<../../../references/Storefront compose project logs-3.png>) Storefront compose project logs | [WR-T005](tasks/WR-T005-routes.md), [WR-T009](tasks/WR-T009-actions.md), [WR-T017](tasks/WR-T017-console.md), [WR-T023](tasks/WR-T023-project.md), [WR-T024](tasks/WR-T024-relationships.md), [WR-T025](tasks/WR-T025-project-streams.md), [WR-T026](tasks/WR-T026-project-console.md), [WR-T032](tasks/WR-T032-search.md) | [WR-T038](tasks/WR-T038-restart.md), [WR-T039](tasks/WR-T039-export-logs.md), [WR-T040](tasks/WR-T040-compose-file.md) |
| [04](<../../../references/Images workspace with open action menu-4.png>) Images workspace with open action menu | [WR-T002](tasks/WR-T002-fixtures.md), [WR-T003](tasks/WR-T003-style.md), [WR-T005](tasks/WR-T005-routes.md), [WR-T006](tasks/WR-T006-feedback.md), [WR-T009](tasks/WR-T009-actions.md), [WR-T011](tasks/WR-T011-images.md), [WR-T012](tasks/WR-T012-image-details.md), [WR-T032](tasks/WR-T032-search.md) | [WR-T037](tasks/WR-T037-selection.md), [WR-T041](tasks/WR-T041-registry.md), [WR-T042](tasks/WR-T042-tag.md), [WR-T043](tasks/WR-T043-push.md), [WR-T045](tasks/WR-T045-run-form.md), [WR-T046](tasks/WR-T046-run-submit.md) |
| [05](<../../../references/Storefront_pgdata volume details-5.png>) Storefront_pgdata volume details | [WR-T002](tasks/WR-T002-fixtures.md), [WR-T003](tasks/WR-T003-style.md), [WR-T005](tasks/WR-T005-routes.md), [WR-T006](tasks/WR-T006-feedback.md), [WR-T013](tasks/WR-T013-split.md), [WR-T014](tasks/WR-T014-volume-details.md), [WR-T024](tasks/WR-T024-relationships.md), [WR-T029](tasks/WR-T029-disk.md), [WR-T032](tasks/WR-T032-search.md) | [WR-T049](tasks/WR-T049-volume-create.md), [WR-T050](tasks/WR-T050-volume-files.md) |
| [06](<../../../references/Live container metrics for api-1-6.png>) Live container metrics for api-1 | [WR-T002](tasks/WR-T002-fixtures.md), [WR-T003](tasks/WR-T003-style.md), [WR-T005](tasks/WR-T005-routes.md), [WR-T009](tasks/WR-T009-actions.md), [WR-T015](tasks/WR-T015-inspection-header.md), [WR-T016](tasks/WR-T016-inspect.md), [WR-T017](tasks/WR-T017-console.md), [WR-T018](tasks/WR-T018-rates.md), [WR-T019](tasks/WR-T019-charts.md), [WR-T032](tasks/WR-T032-search.md) | [WR-T038](tasks/WR-T038-restart.md), [WR-T054](tasks/WR-T054-terminal.md), [WR-T055](tasks/WR-T055-container-files.md) |
| [07](<../../../references/Dockyard Builds_ storefront-api success-7.png>) Dockyard Builds_ storefront-api success | [WR-T013](tasks/WR-T013-split.md) | [WR-T047](tasks/WR-T047-build-history.md), [WR-T048](tasks/WR-T048-build-execution.md) |
| [08](<../../../references/Storefront network details and containers-8.png>) Storefront network details and containers | [WR-T013](tasks/WR-T013-split.md), [WR-T020](tasks/WR-T020-networks.md), [WR-T021](tasks/WR-T021-addresses.md), [WR-T024](tasks/WR-T024-relationships.md), [WR-T032](tasks/WR-T032-search.md) | [WR-T051](tasks/WR-T051-network-create.md), [WR-T052](tasks/WR-T052-network-links.md) |
| [09](<../../../references/Dockyard run container form-9.png>) Dockyard run container form | — | [WR-T044](tasks/WR-T044-run-model.md), [WR-T045](tasks/WR-T045-run-form.md), [WR-T046](tasks/WR-T046-run-submit.md) |
| [10](<../../../references/Dockyard overview dashboard-10.png>) Dockyard overview dashboard | [WR-T004](tasks/WR-T004-shell.md), [WR-T006](tasks/WR-T006-feedback.md), [WR-T027](tasks/WR-T027-overview.md), [WR-T028](tasks/WR-T028-events.md), [WR-T029](tasks/WR-T029-disk.md), [WR-T032](tasks/WR-T032-search.md) | [WR-T038](tasks/WR-T038-restart.md) |

## Existing code to preserve

- `src/app/shell.rs` sets a width request and wraps connection details. `src/app/mod.rs` owns the shared search string, three main destinations and selection-driven detail routing.
- `workload_view.rs` retains keyed rows. The image and volume views currently clear rows during updates. Retain the former continuity when adapting the latter.
- `src/domain/stats.rs` derives CPU while exposing cumulative network and block counters. The current inspection state has no timed history.
- `src/domain/resources.rs` stores network flags and endpoint IDs. Address ranges, measured volume bytes and build history require additional data.
- `src/sync.rs` already receives Engine events for invalidation. Retain that subscription and keep history scoped to the connection.

## Design measurements

At the supplied scale, use a roughly 53 px content header, 40 px page title,
20 px body text, 46–50 px fields, 16–32 px gutters and 8–12 px corners.
Start near a 230 px sidebar, 32 px title, 16 px body and 40 px controls at
1280 × 780. These are comparison targets, with text scaling and usability taking
priority. The reference does not identify a font or scaling factor.

Approximate light colors sampled from 01 are rail `#ECEFF5`, header `#F7F8FA`,
selection `#DAE6FD`, accent `#0350F4`, group `#EFF1F6` and canvas `#FEFEFE`.
Keep native focus and accessible contrast. Use [GTK CSS](https://docs.gtk.org/gtk4/css-overview.html)
for component styling and [DrawingArea](https://docs.gtk.org/gtk4/class.DrawingArea.html)
for traces. [ADR-001](../../decisions/ADR-001-rust-gtk-relm4.md) continues to apply.
