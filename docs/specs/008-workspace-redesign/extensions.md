# Workspace extensions for this release

Approved on 2026-12-15 under [ADR-005](../../decisions/ADR-005-workspace-release.md).
The [execution contract](contracts/extensions.md) applies to each requirement.
No extension permits global prune, forced deletion, elevation or executing preview text.

## 8. inventory and inspection extensions

### Sample CPU and memory for visible rows

- `WX-FR-036` Visible running rows show recent CPU and memory within an explicit request budget.
- `WX-AC-036` Scroll a large inventory and count active requests. Change page and endpoint. Compare one row with a selected-container sample. The approved budget holds and stopped or missing samples never imply measured zero.
- [Task WR-T036](tasks/WR-T036-row-metrics.md)

### Add bulk selection for permitted lifecycle actions

- `WX-FR-037` Visible-row selection names exactly which containers a bulk start or stop will target.
- `WX-AC-037` Filter, select, change inventory and review eligible IDs. Include mixed outcomes and a vanished member. Hidden and ineligible targets cannot enter the submitted batch.
- [Task WR-T037](tasks/WR-T037-selection.md)

### Add restart for existing containers and groups

- `WX-FR-038` Restart is an explicit lifecycle operation with a result for each eligible target.
- `WX-AC-038` Use isolated containers to exercise successful restart, one failure, stale state and refresh after partial completion. Every target is identifiable and the refreshed Engine state determines success.
- [Task WR-T038](tasks/WR-T038-restart.md)

### Export selected logs on explicit request

- `WX-FR-039` A user can save a clearly described selection of log records separately from diagnostics.
- `WX-AC-039` Test cancel, denied write, eviction and mixed streams. Compare the saved selection and verify diagnostic output excludes it. Only the explicitly selected records reach the chosen file.
- [Task WR-T039](tasks/WR-T039-export-logs.md)

### Show a user-authorized Compose file

- `WX-FR-040` A project can display an explicitly selected local file read-only with a clear source indicator.
- `WX-AC-040` Check missing paths, misleading labels, a large file and a canceled picker. Verify no file opens from labels alone. Only user-selected content is displayed and no project operation runs.
- [Task WR-T040](tasks/WR-T040-compose-file.md)

## 9. image, run and build workflows

### Browse a registry and pull an image

- `WX-FR-041` A user can choose a supported registry reference and follow a pull into local inventory.
- `WX-AC-041` Test missing tags, authentication failure, cancellation and a completed pull against a disposable test registry. Only the requested reference is pulled and credentials stay out of diagnostics.
- [Task WR-T041](tasks/WR-T041-registry.md)

### Tag a local image

- `WX-FR-042` An image can gain a validated repository tag without losing its immutable identity.
- `WX-AC-042` Exercise invalid, conflicting and new tags on an isolated image. The tag resolves to the intended ID with no silent overwrite.
- [Task WR-T042](tasks/WR-T042-tag.md)

### Push an exact image reference

- `WX-FR-043` A user can explicitly publish one chosen tag to a reviewed registry destination.
- `WX-AC-043` Use a disposable local registry. Check cancellation before confirmation, rejected credentials and destination digest after success. No upload occurs without confirmation and partial results are visible.
- [Task WR-T043](tasks/WR-T043-push.md)

### Define the Run container draft and validation

- `WX-FR-044` A typed draft represents an exact local image, name and validated runtime configuration.
- `WX-AC-044` Cover duplicate bindings, IPv6, invalid paths, reserved names, missing image, secret values and unsupported options with pure tests. Invalid drafts cannot be submitted and preview output never exposes secret values.
- [Task WR-T044](tasks/WR-T044-run-model.md)

### Build the Run container form

- `WX-FR-045` A local image selection opens a prefilled, editable form that preserves valid inputs across tabs.
- `WX-AC-045` Exercise add and remove rows, tab switches, keyboard navigation, validation, cancel and a missing image. Confirm editing makes no mutation. The form produces the validated draft and can be canceled without side effects.
- [Task WR-T045](tasks/WR-T045-run-form.md)

### Create and start a container through the Engine

- `WX-FR-046` A confirmed draft creates one container and reports start failure separately from creation failure.
- `WX-AC-046` Use disposable fixtures to exercise success, a name conflict, failure after creation and repeated submit. Check refreshed state and retained input. A retry after failed start cannot silently create a duplicate.
- [Task WR-T046](tasks/WR-T046-run-submit.md)

### List and inspect completed builds

- `WX-FR-047` A user can search available build records and examine steps, timings, cache status and logs.
- `WX-AC-047` Test repeated tags, cached steps, failed builds, unavailable providers and missing output with recorded provider fixtures. Build history comes from verified records and image timestamps never masquerade as builds.
- [Task WR-T047](tasks/WR-T047-build-history.md)

### Start and repeat builds

- `WX-FR-048` The user can review build inputs and observe an explicitly requested build or rebuild.
- `WX-AC-048` Use a disposable context. Check excluded files, failed steps, cancellation and successful image inventory refresh. The correct context and platform are used and canceled or failed attempts remain identifiable.
- [Task WR-T048](tasks/WR-T048-build-execution.md)

## 10. storage, networking and connections

### Create a named volume

- `WX-FR-049` A user can submit a validated volume name and inspect the resulting volume.
- `WX-AC-049` Test invalid and duplicate names and creation of a uniquely labeled disposable volume. An existing volume is never misreported as newly created.
- [Task WR-T049](tasks/WR-T049-volume-create.md)

### Browse volumes and download individual files

- `WX-FR-050` An explicitly authorized volume supports a collapsible tree of file metadata loaded one directory at a time, independent of total volume size. Search loaded paths and download individual files. Double-click or press Enter to preview a text file read-only.
- `WX-AC-050` Verify nested folders, metadata, large volumes, single-file downloads, and text-only activation. Exercise traversal attempts, symlinks, permission errors, large entries and canceled downloads using isolated content. Only selected volume data is readable and the source remains unchanged.
- [Task WR-T050](tasks/WR-T050-volume-files.md)

### Create a local network

- `WX-FR-051` A validated network draft produces an identifiable local network.
- `WX-AC-051` Test invalid ranges, overlap, name conflicts and isolated network creation. Only the requested network is created and appears by exact ID.
- [Task WR-T051](tasks/WR-T051-network-create.md)

### Manage a container network attachment

- `WX-FR-052` A user can connect or disconnect a specific container after reviewing the network and target.
- `WX-AC-052` Exercise concurrent changes and failed connections on isolated resources. Verify no unrelated attachment changed. Both resource views reflect the authoritative attachment state.
- [Task WR-T052](tasks/WR-T052-network-links.md)

### Define and activate remote connection profiles

- `WX-FR-053` A user can test and explicitly select an approved remote profile without leaking local session state.
- `WX-AC-053` Use a controlled test endpoint. Check failed trust, canceled switch, an unavailable profile and two Engines with identical resource names. No silent fallback, credential disclosure or cross-Engine action is possible.
- [Task WR-T053](tasks/WR-T053-remote.md)

### Add an interactive container terminal

- `WX-FR-054` An explicitly opened session attaches to the selected running container and closes predictably.
- `WX-AC-054` Test session closure, process exit, stopped container, disconnect and selection changes with an isolated target. Session identity is visible, input never crosses targets and terminal content stays out of diagnostics.
- [Task WR-T054](tasks/WR-T054-terminal.md)

### Browse a container filesystem read-only

- `WX-FR-055` A user can inspect a bounded directory listing for one selected container.
- `WX-AC-055` Check missing, binary, oversized and inaccessible files and a selection change mid-read. Late file data cannot appear under a different container and no file writes occur.
- [Task WR-T055](tasks/WR-T055-container-files.md)
