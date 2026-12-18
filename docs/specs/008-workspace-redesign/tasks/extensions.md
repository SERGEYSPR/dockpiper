# Extension implementation tasks

[Core sequence](README.md) · [Approved requirements](../extensions.md) · [Contract](../contracts/extensions.md)

The maintainer approved these 20 tasks for the same release on 2026-12-15.
All 20 were completed in order after WR-T035. The [combined workspace checks](../evidence.md#pa-007)
passed after WR-T055.

## 8. inventory and inspection extensions

| Task | Outcome | Depends on | References |
| --- | --- | --- | --- |
| [WR-T036](WR-T036-row-metrics.md) | Sample CPU and memory for visible rows | WR-T010, WR-T018 | 01 |
| [WR-T037](WR-T037-selection.md) | Add bulk selection for permitted lifecycle actions | WR-T010 | 01, 04 |
| [WR-T038](WR-T038-restart.md) | Add restart for existing containers and groups | WR-T027 | 03, 06, 10 |
| [WR-T039](WR-T039-export-logs.md) | Export selected logs on explicit request | WR-T026 | 03 |
| [WR-T040](WR-T040-compose-file.md) | Show a user-authorized Compose file | WR-T023 | 03 |

## 9. image, run and build workflows

| Task | Outcome | Depends on | References |
| --- | --- | --- | --- |
| [WR-T041](WR-T041-registry.md) | Browse a registry and pull an image | WR-T012 | 04 |
| [WR-T042](WR-T042-tag.md) | Tag a local image | WR-T012 | 04 |
| [WR-T043](WR-T043-push.md) | Push an exact image reference | WR-T041 | 04 |
| [WR-T044](WR-T044-run-model.md) | Define the Run container draft and validation | WR-T012 | 09 |
| [WR-T045](WR-T045-run-form.md) | Build the Run container form | WR-T044 | 01, 04, 09 |
| [WR-T046](WR-T046-run-submit.md) | Create and start a container through the Engine | WR-T045 | 01, 04, 09 |
| [WR-T047](WR-T047-build-history.md) | List and inspect completed builds | WR-T013, WR-T017 | 07 |
| [WR-T048](WR-T048-build-execution.md) | Start and repeat builds | WR-T047 | 07 |

## 10. storage, networking and connections

| Task | Outcome | Depends on | References |
| --- | --- | --- | --- |
| [WR-T049](WR-T049-volume-create.md) | Create a named volume | WR-T014 | 05 |
| [WR-T050](WR-T050-volume-files.md) | Browse volumes and download individual files | WR-T014 | 05 |
| [WR-T051](WR-T051-network-create.md) | Create a local network | WR-T021 | 08 |
| [WR-T052](WR-T052-network-links.md) | Manage a container network attachment | WR-T021 | 08 |
| [WR-T053](WR-T053-remote.md) | Define and activate remote connection profiles | WR-T030 | 02 |
| [WR-T054](WR-T054-terminal.md) | Add an interactive container terminal | WR-T015, WR-T022 | 02, 06 |
| [WR-T055](WR-T055-container-files.md) | Browse a container filesystem read-only | WR-T015 | 06 |
