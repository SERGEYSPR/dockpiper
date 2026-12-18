# Docker Desktop-Inspired Workload UI Redesign Plan

Historical baseline approved on 2026-09-15. Its presentation and exclusions
are superseded by the [workspace decisions](../008-workspace-redesign/evidence.md#wr-t001)
and [current specification](spec.md). Keep this record for earlier tasks only.

## Outcome

Replace the current text-heavy workload cards with a compact native GTK view
inspired by Docker Desktop:

- standalone containers appear as top-level table rows;
- each Compose project appears as one expandable top-level row;
- expanding a project reveals its containers in the same columns;
- start, stop, and delete actions stay aligned at the right edge of each row;
- selecting a container opens the existing inspection experience;
- existing Docker safety, grouping, refresh, and partial-failure behavior is
  preserved.

This is a presentation and interaction redesign, not a Docker Desktop feature
parity project or a pixel-for-pixel clone.

## Current-state findings

The existing implementation already owns the required behavior:

- `src/domain/workloads.rs` classifies containers by exact Compose labels,
  derives project state/counts, filters search results, and exposes safe action
  eligibility.
- `src/sync.rs` and the Docker gateway own asynchronous lifecycle operations,
  authoritative refresh, observation, and project deletion.
- `src/app/mod.rs` already tracks search, expansion, selection, in-flight
  targets, confirmations, results, and container inspection.

The redesign is needed because `src/app/mod.rs` currently rebuilds a vertical
box of `gtk::Expander` widgets and card-like rows on every view update. Each
container's service, name, state, image, health, ports, and ID are concatenated
into one long button label. Project actions live inside the expanded content,
and confirmations/results occupy inline space above the list. This prevents
stable column alignment and produces a UI unlike the supplied reference.

The working tree also contains unrelated in-progress feature 004 inspection
changes. Implementation must preserve those changes and integrate through the
existing container-selection messages rather than rewriting inspection.

## Target experience

### Application shell

- Use a restrained Docker Desktop-like shell: compact header, left navigation
  rail, primary content surface, and bottom connection/status area.
- Make `Containers` the active destination.
- Add only destinations backed by implemented views. Do not add clickable dead
  entries for Builds, Extensions, Dev Environments, Docker Hub, or other Docker
  Desktop products.
- Keep Engine connection health and refresh available without consuming a full
  content row. Errors remain visible and include the current safe diagnostic
  text.
- Keep native libadwaita colors, focus treatment, typography, and light/dark
  adaptation. Custom CSS should define spacing and hierarchy, not replace
  theme colors with a hard-coded blue clone.

### Containers page

The page contains:

1. title and short inventory summary;
2. search field and refresh action;
3. one scrollable hierarchical table;
4. non-blocking result/error feedback;
5. modal confirmation for destructive actions.

The initial table columns are:

| Column | Standalone container | Compose project | Expanded project child |
| --- | --- | --- | --- |
| Name | status dot, container name | chevron, project status, project name, member count | indented status, service with container name as secondary text |
| Container ID | short ID | blank | short ID |
| Image | image reference | blank or `Multiple` only when useful | image reference |
| Port(s) | normalized published ports | blank | normalized published ports |
| Status | Engine status and health | derived project state and running/total summary | Engine status and health |
| Actions | lifecycle and safe delete | start eligible, stop eligible, delete project | lifecycle and safe individual remove |

Names are the primary activation target and open container inspection for
container rows. Project-name activation expands or collapses the project.
Action buttons do not also activate the row.

### Hierarchy and ordering

- Replace the visually separate `Standalone` section with top-level standalone
  rows in the same table as Compose projects.
- A Compose project has exactly one parent row, keyed by its exact
  `ComposeProjectName`; its member containers never also appear at top level.
- Search retains a matching project when its project name matches and retains
  a parent when any child matches. A matching result may auto-reveal children
  visually without overwriting the user's remembered expansion preference.
- Preserve deterministic sorting. Define one explicit top-level ordering in
  the specification before implementation; recommended: case-insensitive
  display name across project and standalone rows with exact identity as the
  final tie-breaker.
- Keep scaled replicas and one-off Compose containers as separate child rows.

### Row actions

- Use compact symbolic icon buttons with accessible labels and tooltips.
- A standalone or child container exposes the applicable lifecycle action:
  start for `Created`/`Exited`, stop for supported active states, and no unsafe
  substitute for unknown or transitioning states.
- A container delete action remains available only when the existing domain
  eligibility allows non-forced, volume-preserving removal.
- A project row exposes start when it has startable members, stop when it has
  active members, and delete when the feature 003 preconditions are satisfied.
  Mixed projects may expose both start and stop.
- In-flight actions replace the affected control with a spinner or busy state,
  disable conflicting actions, and retain stable row geometry.
- Disabled controls explain stale inventory, transitions, or unsupported
  states through accessible descriptions/tooltips; color alone is never the
  explanation.

Project deletion continues to mean the existing down-equivalent operation:
confirmed project containers and exact project-labelled networks are removed,
while volumes, images, and external/unlabelled/unrelated networks are
preserved.

### Confirmation and feedback

- Move individual removal and Compose project deletion out of the inline
  `confirmation` box into an `adw::AlertDialog` or equivalent modal dialog.
- Individual removal shows the container name and short ID.
- Project deletion shows the existing immutable plan: containers, networks,
  and preserved resource classes. Preparing the plan has an explicit busy
  presentation.
- Replace the always-reserved result label with an in-content banner or toast.
  Partial batch/project failures must remain inspectable and must not be
  summarized as success.
- Authoritative Engine refresh, rather than optimistic presentation, remains
  the source of final row state.

## Explicit exclusions

The screenshot contains controls that are not part of this plan:

- global application search;
- aggregate CPU/memory metrics and charts;
- per-row live CPU in the list;
- `Last started` values;
- bulk-selection checkboxes and bulk actions;
- create/run, Compose up/build, terminal/exec, kebab-menu operations, or prune;
- Docker Desktop services such as Scout, Hub, extensions, and dev environments.

`ContainerSummary` has creation time and Engine status, but not a reliable
last-started timestamp. Runtime CPU/memory currently exists only for the
selected container observation flow. Adding those screenshot fields would
require a separately specified multi-container stats/inspection lifecycle and
is deliberately not hidden inside a visual redesign.

## Specification alignment

The approved design requires the following authoritative feature alignment:

1. Amend WM-US-001, WM-FR-004, WM-AC-001, and the glossary wording so
   standalone containers are top-level workload rows rather than members of a
   visible `Standalone` section.
2. Add requirements and acceptance coverage for the columnar hierarchy,
   project-row expansion, row activation, project-level aligned actions,
   destructive dialogs, responsive degradation, and visible/accessible
   in-flight state.
3. Record the agreed top-level sort rule and the search/temporary-expansion
   behavior in `spec.md` and `data-model.md`.
4. Update `contracts/workload-actions.md` only for UI presentation rules; do
   not change the existing Docker gateway action contract.
5. Re-run `checklist.md` and update task traceability before implementation.
6. Add new immutable follow-up task IDs (recommended `WM-T008` onward) rather
   than rewriting completed task history. Cross-reference feature 003 deletion
   confirmation and feature 004 inspection selection where they are consumed.

No new ADR is expected unless implementation discovers a durable navigation or
list-model decision that affects the image and volume features as well.

## Technical design

### Source boundaries

Refactor the presentation out of the current monolithic `src/app/mod.rs` while
leaving domain and Docker behavior in place:

```text
src/app/mod.rs                         root coordination and modal confirmations
src/app/shell.rs                       header, navigation, connection status
src/app/workload_view.rs               keyed hierarchy, rows, actions, responsiveness
src/app/style.css                      spacing and workload-table styling
src/domain/workloads.rs                existing pure grouping/eligibility logic
src/sync.rs                            existing action/refresh/observation owner
```

The GTK-facing list projection does not absorb grouping, eligibility, or
deletion semantics from the domain. Modal coordination stays at the root
because it consumes the existing feature 002 and 003 confirmation state.

### Persistent hierarchical list

- Replace full widget-tree reconstruction with a persistent `gtk::ColumnView`.
- Project the `WorkloadTree` into GTK row objects with stable keys and use
  `gio::ListStore` plus `gtk::TreeListModel`/`gtk::TreeExpander` for Compose
  children.
- Bind cells through factories; update row properties during keyed inventory
  reconciliation instead of recreating every button and signal handler.
- Retain expansion by exact project key and selection by full container ID.
  Restore focus to the same row/action when it still exists.
- Keep the current scroll position or visible row anchor across unrelated
  refreshes. If the selected row disappears, move focus predictably to the
  nearest surviving row and close obsolete inspection.
- Keep Engine/domain models out of long-lived GTK objects where possible; use a
  small immutable or property-backed presentation projection.

Implementation selected the documented fallback: persistent keyed `gtk::Grid`
row components with shared `gtk::SizeGroup` columns. This preserves aligned
parent/child action cells and reconciles surviving rows in place. It does not
return to concatenated button labels or rebuild the entire list on each event.

### Responsive behavior

- Name and Actions remain visible at all supported window widths.
- Hide lower-priority columns in this order as width shrinks: Container ID,
  Port(s), Image. Keep Status if practical; otherwise move status below Name.
- Expose hidden values in the inspection page and row tooltip/accessibility
  text, not through horizontal truncation alone.
- At wide widths, align every parent and child to the same column grid.
- Establish and test a minimum usable window width; do not depend on the
  1536-pixel reference screenshot.

### Icons and styling

- Prefer symbolic icons from the installed GTK icon theme for expand,
  start, stop, refresh, and delete.
- Supply a small application-owned resource only when a required semantic icon
  is unavailable; do not import Docker Desktop proprietary artwork.
- Use CSS classes for row height, indentation, separators, muted secondary
  text, status dots, hover, selected, and destructive emphasis.
- Map status through semantic classes (`running`, `stopped`, `mixed`,
  `transitioning`, `unhealthy`, `unavailable`) and verify both light and dark
  themes.

## Delivery sequence

### 1. Align specifications and add presentation tests

- Make the required feature 002 artifact amendments.
- Define presentation rows and stable-key invariants in the data model.
- Add test fixtures for standalone, running/stopped/mixed projects, scaled
  services, missing labels, long values, and stale/in-flight states.
- Add failing component/model tests for the new hierarchy and action mapping.

### 2. Introduce the shell and visual resources

- Extract the root shell from `src/app/mod.rs`.
- Add the Containers page header, compact connection/refresh placement,
  navigation surface, CSS resource loading, and theme-safe base styles.
- Keep existing workload rendering temporarily available until the new list is
  functional so the change can be reviewed incrementally.

### 3. Build and reconcile the hierarchical table

- Implement the presentation row projection and persistent tree model.
- Add aligned columns, project expanders, standalone rows, Compose children,
  search filtering, ordering, selection, and row activation.
- Reconcile live inventory changes without losing valid expansion, focus,
  selection, or scroll context.

### 4. Wire lifecycle actions and dialogs

- Connect icon actions to the existing `AppMsg`/`ActionRequest` paths.
- Render eligibility, in-flight state, preparation state, and partial results.
- Replace inline destructive confirmations with modal dialogs while preserving
  immutable targets and existing feature 003 barriers.
- Confirm that container activation still starts/cancels the feature 004
  observation lifecycle correctly.

### 5. Polish, verify, and remove the old renderer

- Complete responsive, keyboard, screen-reader, tooltip, light/dark, empty,
  loading, disconnected, and stale presentations.
- Remove `container_row_text`, the old card/expander renderer, and obsolete
  inline confirmation/result widgets only after the replacement paths pass.
- Update implementation evidence and roadmap/task status with measured results.

## Verification

### Automated

- Pure tests: projection identity, ordering, status presentation, group counts,
  filtering, and action-to-message mapping.
- Component tests: expand/collapse, project and container activation, enabled
  and disabled actions, in-flight geometry/state, dialog cancellation and
  confirmation, refresh reconciliation, row disappearance, and partial-result
  feedback.
- Regression tests: exact Compose grouping, safe removal, project deletion
  planning, feature 004 selection/observation cancellation, and search fields.
- Standard gates:

  ```text
  cargo fmt --check
  cargo check --features ui
  cargo clippy --all-targets -- -D warnings
  cargo test
  ```

### Graphical and real-Engine evidence

- Capture light and dark theme screenshots at wide, default, and minimum widths
  using fixtures that contain standalone containers plus stopped, running, and
  mixed Compose projects.
- Keyboard-only smoke: search, row traversal, expansion, inspection activation,
  actions, destructive confirmation, cancellation, and focus restoration.
- Assistive-technology smoke: column names, hierarchy level/expanded state,
  status, disabled reason, and uniquely named actions are announced.
- Real Engine fixture: exercise one standalone container and one uniquely
  labelled Compose project through start, stop, individual safe removal, and
  confirmed project deletion. Clean only exact fixture resources.
- Refresh/event smoke: preserve valid expansion, selection, focus, and visible
  position while unrelated Docker events arrive.

## Acceptance gate

The redesign is ready to replace the old renderer when:

- every Engine container appears exactly once as either a top-level standalone
  row or a child of exactly one Compose project row;
- a Compose project can be expanded and can start, stop, and enter its existing
  confirmed delete flow from its parent row;
- container rows retain safe lifecycle/removal behavior and open inspection;
- no stale, transitioning, or in-flight resource can trigger a conflicting
  operation;
- partial failures remain explicit and final state comes from Engine refresh;
- the table remains usable by keyboard and assistive technology in light/dark
  themes and at the minimum supported width;
- old text-card rendering is removed and repository-wide quality gates pass;
- updated feature 002/003/004 artifacts and evidence agree with the delivered
  behavior.

## Approved decisions

Implementation uses these approved defaults:

- unified top-level sorting of project and standalone rows by display name;
- no running-only toggle in this slice;
- `Status` instead of unsupported `Last started` and list-wide CPU columns;
- modal destructive confirmations and non-blocking result feedback;
- native theme styling inspired by Docker Desktop rather than brand copying;
- navigation entries only for views that actually exist.
