# GTK 4 workspace implementation tasks

[Specification](../spec.md) · [Plan and checks](../plan.md) · [Ten references](../research.md) · [Evidence](../evidence.md) · [Approved extensions](extensions.md)

**Start with [WR-T001](WR-T001-baseline.md)** to align the earlier redesign and the current feature contracts.
The first visual milestone is [WR-T010](WR-T010-containers-check.md). Review it before applying the table and detail patterns to the other inventories.
The complete local workspace ends at [WR-T035](WR-T035-acceptance.md).

The 35 core tasks appear in implementation order. Dependencies are the minimum prerequisites.
Use the status in each task file. Advance only after the [readiness checks](../../../PROCESS.md) pass.
Several tasks touch the same application state, so the sequence assumes one integrator.
The [20 extensions](extensions.md) followed WR-T035 in the same release.
All 55 tasks are complete. See the [combined acceptance results](../evidence.md#pa-007).

## 1. Shell and shared controls

| Task | Outcome | Depends on | References |
| --- | --- | --- | --- |
| [WR-T001](WR-T001-baseline.md) | Align the redesign with existing specifications | — | 01, 03, 04, 05, 06 |
| [WR-T002](WR-T002-fixtures.md) | Capture the current application with repeatable fixtures | WR-T001 | 01, 04, 05, 06 |
| [WR-T003](WR-T003-style.md) | Define typography, colors and icons | WR-T002 | 01, 02, 04, 05, 06 |
| [WR-T004](WR-T004-shell.md) | Constrain the sidebar and reposition the header | WR-T002, WR-T003 | 01, 02, 10 |
| [WR-T005](WR-T005-routes.md) | Preserve navigation, breadcrumbs and page filters | WR-T004 | 01, 03, 04, 05, 06 |
| [WR-T006](WR-T006-feedback.md) | Unify page controls and recovery states | WR-T005 | 01, 04, 05, 10 |

## 2. Containers as the first complete screen

| Task | Outcome | Depends on | References |
| --- | --- | --- | --- |
| [WR-T007](WR-T007-grouping.md) | Define grouped and flat workload rows | WR-T006 | 01 |
| [WR-T008](WR-T008-table.md) | Render the aligned Containers table | WR-T006, WR-T007 | 01 |
| [WR-T009](WR-T009-actions.md) | Place lifecycle actions and confirmations consistently | WR-T008 | 01, 03, 04, 06 |
| [WR-T010](WR-T010-containers-check.md) | Accept the first complete screen | WR-T009 | 01 |

## 3. Images and volumes

| Task | Outcome | Depends on | References |
| --- | --- | --- | --- |
| [WR-T011](WR-T011-images.md) | Rebuild the local Images inventory | WR-T010 | 04 |
| [WR-T012](WR-T012-image-details.md) | Organize image details and removal feedback | WR-T011 | 04 |
| [WR-T013](WR-T013-split.md) | Introduce adaptive list and detail panes for volumes | WR-T010 | 05, 07, 08 |
| [WR-T014](WR-T014-volume-details.md) | Display attachments and protect volume removal | WR-T013 | 05 |

## 4. Container inspection

| Task | Outcome | Depends on | References |
| --- | --- | --- | --- |
| [WR-T015](WR-T015-inspection-header.md) | Rebuild the container header and tabs | WR-T010 | 06 |
| [WR-T016](WR-T016-inspect.md) | Structure container Overview and Inspect | WR-T015 | 06 |
| [WR-T017](WR-T017-console.md) | Build the shared dark log viewer | WR-T015 | 03, 06 |
| [WR-T018](WR-T018-rates.md) | Derive a bounded time series from container statistics | WR-T015 | 06 |
| [WR-T019](WR-T019-charts.md) | Render accessible GTK metric cards | WR-T018 | 06 |

## 5. Networks, settings and projects

| Task | Outcome | Depends on | References |
| --- | --- | --- | --- |
| [WR-T020](WR-T020-networks.md) | Add a read-only Networks workspace | WR-T013 | 08 |
| [WR-T021](WR-T021-addresses.md) | Expose network addresses and verified membership | WR-T020 | 08 |
| [WR-T022](WR-T022-connection.md) | Show local Engine diagnostics in Settings | WR-T010 | 02 |
| [WR-T023](WR-T023-project.md) | Open Compose projects and their services | WR-T010, WR-T015 | 01, 03 |
| [WR-T024](WR-T024-relationships.md) | Connect project Networks and Volumes tabs | WR-T014, WR-T021, WR-T023 | 03, 05, 08 |
| [WR-T025](WR-T025-project-streams.md) | Merge project log streams within explicit limits | WR-T023, WR-T017 | 03 |
| [WR-T026](WR-T026-project-console.md) | Add service filtering and follow to project Logs | WR-T025 | 03 |

## 6. Overview and workspace tools

| Task | Outcome | Depends on | References |
| --- | --- | --- | --- |
| [WR-T027](WR-T027-overview.md) | Link resource counts and Compose projects from Overview | WR-T012, WR-T014, WR-T020, WR-T023 | 10 |
| [WR-T028](WR-T028-events.md) | Retain recent local events for Overview | WR-T027 | 10 |
| [WR-T029](WR-T029-disk.md) | Report measured resource usage and volume sizes | WR-T027 | 05, 10 |
| [WR-T030](WR-T030-local-settings.md) | Test and persist a local Unix socket preference | WR-T022 | 02 |
| [WR-T031](WR-T031-appearance.md) | Add system, light and dark appearance preferences | WR-T030 | 02 |
| [WR-T032](WR-T032-search.md) | Open local resources from Ctrl K | WR-T027, WR-T021, WR-T024 | 01, 02, 03, 04, 05, 06, 08, 10 |

## 7. Acceptance and convergence

| Task | Outcome | Depends on | References |
| --- | --- | --- | --- |
| [WR-T033](WR-T033-accessibility.md) | Verify keyboard, contrast and responsive behavior | WR-T016, WR-T019, WR-T026, WR-T028, WR-T029, WR-T031, WR-T032 | 01, 02, 03, 04, 05, 06, 08, 10 |
| [WR-T034](WR-T034-resilience.md) | Exercise live refresh, memory bounds and failure recovery | WR-T033 | 01, 03, 04, 05, 06, 08, 10 |
| [WR-T035](WR-T035-acceptance.md) | Converge the redesign and record acceptance | WR-T034 | 01, 02, 03, 04, 05, 06, 08, 10 |
