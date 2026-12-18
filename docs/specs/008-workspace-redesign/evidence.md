# Workspace acceptance evidence

For each task record the
revision, command or steps, fixtures, result, relevant screenshots, test environment
and unresolved differences. Label synthetic and real Engine runs separately.
Store only sanitized artifacts. Approved extensions follow WR-T035 in this release.

## WR-T001

[Align the redesign with existing specifications](tasks/WR-T001-baseline.md) · Done · 2026-12-15 · working tree based on `55749b1`

WR-AC-001 reviewed [the previous design](../002-workload-management/docker-desktop-redesign-plan.md)
against the [workspace contract](contracts/workspace.md). The following decisions supersede
earlier presentation clauses. Existing implementation evidence remains historical.

| Earlier behavior | Core baseline and owner | Acceptance |
| --- | --- | --- |
| Projects interleaved with standalone rows | WM-FR-015/020, grouped projects then Standalone, or flat containers | WM-AC-001/008, WR-AC-004 |
| Project names toggle expansion, ID column and inline delete | WM-FR-016/017, chevrons expand, names open Services from WR-T023, ID in inspection and secondary actions in a menu | WM-AC-008/009, WR-AC-005/013 |
| Native accent only, no global search | WR-FR-002/015, scoped blue selection, native focus and high contrast, local Ctrl K separate from page filters | WM-AC-010, WR-AC-002/015/016 |
| Previous sample only | CI-FR-008 and WR-FR-010, bounded selected-running history with rates and gaps | CI-AC-005/006/008, WR-AC-010 |
| Single-container logs | WR-FR-009 adds a separate bounded project owner without starting stats | WR-AC-009 |

Checked contracts for [001](../001-engine-inventory/contracts/docker-gateway.md),
[003](../003-compose-project-deletion/contracts/project-deletion.md),
[005](../005-image-management/contracts/image-actions.md) and
[006](../006-volume-management/contracts/volume-actions.md). Local settings respect
EI-FR-002/003. Event history reuses invalidation, network inspection reuses exact
IDs and usage is an optional read. WR-AC-011/012/014 cover those reads. WR-AC-005/006/007/013
preserve confirmed project cleanup and retries, exact image references and named
volume confirmation. Native Docker Desktop and ADR-001 remain unchanged.
No new mutation or optional capability was enabled.

Documentation checks passed for task metadata, dependencies, requirement and
acceptance coverage, local links and `git diff --check`. No runtime changes in this task.

## WR-T002

[Capture the current application with repeatable fixtures](tasks/WR-T002-fixtures.md) · Done · 2026-12-15 · working tree based on `55749b1`

Synthetic baseline for WR-AC-002, GTK 4.24.1 and libadwaita 1.10.0,
light preference, 1× X11 under Xvfb with Cairo. The [capture CLI](../../../tests/workspace_capture.py)
uses Python 3, Pillow, XTest and xwininfo. Run from the repository root.
Each name saves a PNG, `x,y` clicks and `WIDTHxHEIGHT` resizes the window.
Coordinates below refer to the pre-redesign shell.

```bash
cargo build --locked
root=$(mktemp -d)
for endpoint in short long; do
  flag=
  if [ "$endpoint" = long ]; then flag=--long; fi
  for run in 1 2; do
    out="$root/$endpoint-$run"
    mkdir -p "$out"
    strace -f -e connect -o "$out/connect" xvfb-run -a -s '-screen 0 1650x1050x24' \
      dbus-run-session -- python3 tests/workspace_capture.py $flag "$out" \
      1280x780 containers 60,195 images 60,260 1280x780 volumes \
      1586x992 wide-volumes 60,195 wide-images 60,130 wide-containers
  done
done
echo "$root"
```

All 24 captures under `/tmp/wr-coordinator/002/{short,long}-{1,2}` had the requested
dimensions. Repeated PNG pairs differed only in the connection footer (Pillow
`ImageChops.difference`). The Images usage column identified all eight containers.
Storefront had web-1, api-1 and db-1 running. Analytics had redis-1 running and
worker-1 stopped. Standalone grafana and registry ran and mailpit was stopped.
Eight distinct tags and five local volumes appeared, with only storefront_pgdata
attached to storefront-db-1. Relative image ages depend on the capture date.
The connection traces showed the private socket for each run and no user or
system Docker socket. All four temporary socket directories were removed by
the fixture on exit. Only the output directory needs manual cleanup.

At y=310 the first pixel after the sidebar background had the same x coordinate
in both runs and for both socket lengths.

| Window | Containers | Images | Volumes |
| --- | ---: | ---: | ---: |
| 1280 × 780 | 336 | 304 | 131 |
| 1586 × 992 | 354 | 354 | 354 |

Opening Volumes initially grew the narrow window to 1446 pixels, so the script
requests 1280 again after navigation. The 205-pixel shift at fixed width fails
the one-pixel goal. WR-T004 owns the correction and accessibility checks.

## WR-T003

[Define typography, colors and icons](tasks/WR-T003-style.md) · Done · 2026-12-15 · working tree based on `55749b1`

WR-AC-002 styling checks used the synthetic WR-T002 fixture and GTK environment.
Application startup installs a provider before the shell is built. Libadwaita
appearance and contrast changes reload the palette. The UI build uses
`glib-compile-resources` to embed [original symbolic icons](../../../data/icons/README.md)
with system fallback names. No network fetches or runtime asset paths are required.

Ran `cargo fmt --check`, `cargo build --offline --locked`,
`cargo clippy --offline --locked --all-targets -- -D warnings` and
`cargo test --offline --locked --lib` (51 passed). GTK emitted no style or icon
warnings. Screenshots in `/tmp/wr-coordinator/003` came from the capture CLI
with additional XTest Tab and Enter input.

1. `light.png` and `nav.png` at 1280 × 780 showed selection on Containers
   and a distinct focus ring after two Tabs on Images. Active and disabled
   actions differed in opacity. Mixed, running and exited states had text.
2. `ADW_DEBUG_COLOR_SCHEME=prefer-dark` at 1586 × 992 produced `dark.png`
   with light text, outline icons and blue selection on dark surfaces.
3. `ADW_DEBUG_HIGH_CONTRAST=1` with `gtk-font-name=Adwaita Sans 14` and
   `gtk-icon-theme-name=WR-Absent` in the fixture's private GTK settings
   retained the icons and readable status text. Three Tabs and Enter opened
   Volumes (`contrast-nav.png` and `contrast-enter.png`). Navigation stayed
   usable. At this stage the existing tables forced the window from 1598 to
   2030 pixels wide, clipping content on the virtual screen. WR-T004, WR-T008
   and WR-T013 own the fixed rail and responsive inventories.

## WR-T004

[Constrain the sidebar and reposition the header](tasks/WR-T004-shell.md) · Done · 2026-12-15 · working tree based on `55749b1`

WR-AC-002 passed using the synthetic WR-T002 Engine and X11 environment.
Ran `cargo fmt --check`, `cargo build --locked --offline` and
`cargo clippy --offline --locked --all-targets -- -D warnings`. No GTK warnings.
Screenshots and test scripts are under `/tmp/wr-coordinator/004`.

1. Ran `bash /tmp/wr-coordinator/004/test.sh` with the capture CLI extended
   for XTest keys. In both `short` and `long` captures, opened Containers,
   grafana, Images, analytics-worker:dev, Volumes and analytics_cache at each
   width. At y=430 the rail border stayed at x=234 for 1280 × 780 and x=289
   for 1586 × 992 across all six views and both paths. No window growth and
   zero pixels of drift. `long/details.png` shows the entire socket in the
   selectable Local Engine popover.
2. With Adwaita Sans 14 and high contrast, F9, Tab, Tab, Enter opened Volumes
   at 1280 × 780 with the same border (`contrast/focus.png` and
   `contrast/volumes.png`). At 960 × 700 the overlay opened with F9.
   Tab and Enter opened Images and returned focus to the navigation button.
   Dark mode also showed selection, with Escape dismissing the overlay.
3. Ran `xvfb-run -a -s '-screen 0 1650x1050x24' dbus-run-session -- bash /tmp/wr-coordinator/004/wmtest.sh`
   with privately extracted Fluxbox. XTest dragged the content header from
   (700,26) by (80,60), moving the window by exactly that amount. Native
   maximize produced 1650 × 1029. Close exited with code 0.

The existing tables can scroll horizontally inside their panes. Enlarged text
still ellipsizes workload names pending WR-T008. WR-T011 and WR-T013 own
responsive image and volume content. Resource breadcrumbs follow in WR-T005.

## WR-T005

[Preserve navigation, breadcrumbs and page filters](tasks/WR-T005-routes.md) · Done · 2026-12-15 · working tree based on `55749b1`

WR-AC-003 navigation checks used the WR-T002 synthetic Engine under Xvfb.
Ran `cargo fmt --check`, `cargo build --offline --locked`,
`cargo clippy --offline --locked --all-targets -- -D warnings` and
`cargo test --offline --locked --lib` (52 passed). The new test exercises
late replies for the same key across selection and connection changes and a
mismatched resource identity. The GTK runs used `bash /tmp/wr-coordinator/005/test.sh`
with an XTest extension to the capture CLI. Screenshots are beside the script.

1. At 1280 × 780, filtered Containers by `store`, opened storefront-api-1
   during a two-second inspect delay, switched to Images and filtered by
   `redis`. Alt+Left from redis:7, then switching pages restored each filter
   and selected row (`imgback.png`, `restored.png`, `imgreturn.png`).
   Only the current parent was highlighted. Enter reopened the container.
2. Removed that child in the fixture and refreshed while inspection was
   pending. The app returned to the filtered list with no stale selection.
   Enter opened storefront-db-1 at the former index (`removed.png`,
   `remaining.png`). Both cancelled HTTP requests closed before the fixture
   could write the delayed replies, producing expected server-side broken pipes.
3. At 1280 × 460, scrolled both inventories before opening details. Alt+Left
   for Containers and the clickable Images breadcrumb retained the visible rows
   at their previous offsets (`scrolled.png` vs `scrollback.png` and
   `imgscrolled.png` vs `imgscrollback.png`). Enter reopened each selection.
   Enter on the Volumes breadcrumb restored analytics_cache (`volumeback.png`).

No live Engine mutations. WR-T006 covers stale-category feedback and recovery.

## WR-T006

[Unify page controls and recovery states](tasks/WR-T006-feedback.md) · Done · 2026-12-15 · working tree based on `55749b1`

WR-AC-003. Native GTK under Xvfb, Cairo at 1×, 1280×780 and 960×700.
Used a temporary synthetic variant of the capture fixture in
`/tmp/wr-coordinator/006/capture.py`. No live Engine writes.
Screenshots and HTTP request logs are in that directory.

1. Delayed the initial inventory, searched Images for `missing`, cleared the
   entry and returned an empty inventory. Loading, 0 of 8, 8 and 0 appeared
   separately. Failing the next image list request showed unavailable and an
   unknown count (`loading`, `unmatched`, `cleared`, `emptyimg`, `unavailable`).
2. Failed image refresh with HTTP 500 after a good snapshot. Stale rows
   remained visible, removal was disabled and Containers still had working
   controls. Retry uses the existing full inventory refresh and restored
   the image list (`staleunused`, `unrelated`, `recoveredunused`).
3. Confirmed synthetic analytics cleanup and switched to Images during
   a delayed network conflict. The error stayed on Containers after its
   project disappeared. Details showed the failed network and per-target
   results. Retry inspected and deleted only the original network ID
   (409 then 204). Success cleared after four seconds with no idle gap
   (`during`, `partial`, `details`, `success`, `reset`, `partial.log`).

Passed `cargo build --offline --locked`, `cargo test --offline --locked --lib`
(54 tests), `cargo fmt --check`, `cargo clippy --offline --locked --all-targets
-- -D warnings` and `git diff --check`. Status and grouping controls follow
in WR-T007 and WR-T008.

## WR-T007

[Define grouped and flat workload rows](tasks/WR-T007-grouping.md) · Done · 2026-12-15 · working tree based on `55749b1`

WR-AC-004 projection checks passed with `cargo test --locked --offline --lib workloads`
(7 tests) and the full library suite (56 tests). The synthetic eight-container
case returned each full ID once in grouped and flat modes, six running and
two stopped. Filtering to stopped retained the two IDs across modes. Clearing
the filter and reversing the input order preserved both expanded projects.
Additional cases covered case-distinct projects, a real Standalone project,
missing services, replicas, stopped-only groups, stale counts and combined
search/status matches retaining the full action sets. Paused counts as running
and Created, Exited and Dead count as stopped, as in project totals.

The GTK capture fixture under Xvfb at 1280×780 showed both groups before
Standalone and preserved disclosure on refresh. Reproduce with
`tests/workspace_capture.py` steps `1280x780 default 280,259 280,425 expanded 1229,158 refresh`.
Local captures are in `/tmp/wr-coordinator/007/`. Mode and status controls,
column alignment and footer presentation belong to WR-T008. Build, rustfmt,
strict all-target Clippy and `git diff --check` passed.

## WR-T008

[Render the aligned Containers table](tasks/WR-T008-table.md) · Done · 2026-12-15 · working tree based on `55749b1`

WR-AC-004 passed in GTK under Xvfb with the synthetic Engine from WR-T002.
Run `tests/workspace_capture.py` with these steps after the output directory.

```text
1280x780 default 284,257 286,380 expanded 840,158 780,284 stopped 1045,160 flat
840,158 780,210 flat-all 1045,160 1228,163 refreshed 1586x992 wide 960x700 narrow 640x640 compact
```

Local captures in `/tmp/wr-coordinator/008/` show both projects expanded,
two stopped matches in both modes, then eight unique containers, six running
and two stopped after restoring grouping and refreshing. Header, group and
container columns lined up. At 640 pixels the table kept names, states and
actions. Plain ports have binding details in tooltips. IDs remain searchable
and available in inspection. No bulk selection, launch links or metrics appear.

A local fixture variant (`focus.py`) used four Tab presses after opening analytics.
A container update event caused another inventory read with a long replacement
name, image and five bindings for the same ID. The keyboard outline stayed
on that row (`before.png`, `after.png`). Ellipses kept columns clear at 960 pixels.
Build, rustfmt, strict all-target Clippy, 56 library tests and diff checks passed.
Secondary actions remain inline until WR-T009.

## WR-T009

[Place lifecycle actions and confirmations consistently](tasks/WR-T009-actions.md) · Passed on 2026-12-15

GTK under Xvfb, isolated rootless Engine 29.1.3 and local `wr-fixture:local`.
Captures in `/tmp/wr-coordinator/009` include the following checks.

1. With Running selected, a double click on Start in the collapsed mixed
   project started only hidden member `66abe15d22e0`. Both members remained
   running. With Stopped selected, Stop in the overflow menu stopped only
   hidden active member `7c1313383b66`. The project stayed collapsed and the
   list stayed open (`filtered.png`, `filteredstop.png`, `filteredstart.png`).
2. Cancel left stopped container `98d76a90d51b` in place. Down and Enter in
   the menu opened the exact-ID dialog with Cancel focused. Confirm removed
   that ID and preserved the volume (`lightdialog.png`, `removed.png`).
   Cancelling project deletion also preserved both members.
3. After confirmation the Engine removed both project containers and network
   `42563e241b10`. An unrelated attached container blocked `189c6a8dec97`.
   The persistent details named the failed ID. After disconnecting the fixture,
   retry removed only that network, preserving the replacement `ca87bd6400ee`
   with the successful network's name, unrelated network `595e11ca4fb5`,
   the keeper container, named volume and image (`details.png`, `retry.png`).
   Removed all task fixtures after verification.
4. A synthetic inventory HTTP 500 retained stale rows and disabled mutations
   with a menu explanation. The next refresh restored the actions
   (`unavailable.png`, `recovered.png`). Build, rustfmt, strict all-target
   Clippy, 56 library tests and diff checks passed.

## WR-T010

[Accept the first complete screen](tasks/WR-T010-containers-check.md) · Done · 2026-12-15 · working tree based on `55749b1`

WR-AC-004/005. Compared [01](<../../../references/Dockyard Container Management Dashboard-1.png>)
and WR-T002 with native GTK under the same Xvfb setup. The synthetic Engine
and screenshots in `/tmp/wr-coordinator/010/` contain no live resources.
Repeat the WR-T008 capture sequence and then run each line below in a fresh
[fixture](../../../tests/workspace_capture.py) after the output directory.

```text
1280x780 284,257 286,380 1215,341 menu 1111,422 dialog 150,223 cancelled event:fail stale event:update recovered
1280x460 284,257 286,380 key:Tab key:Tab key:Tab key:Tab key:Tab key:Tab key:Tab before event:update after drop:storefront-web-1 removed key:Return next
1280x460 284,257 286,380 370,161 key:s key:t key:o key:Tab key:Tab key:Tab key:Tab key:Tab key:Tab key:Tab searchbefore event:update searchafter
```

1. At y=310 the rail edge moved from x=336 to 234 at 1280×780 and from
   x=354 to 289 at 1586×992. It stayed at 234 through filtering, grouping
   and recovery. The old binary grew 960×700 to 1158×700. The new one kept
   960×700 with an overlay rail, aligned columns and vertical scrolling.
   At 640×640 both light and dark kept Name, Status and Actions visible.
2. Both modes showed exactly worker and mailpit under Stopped. Clearing,
   regrouping and refreshing restored all eight rows, six running and two
   stopped. Pillow found identical pixels in expanded and refreshed.
   Cancel preserved the exact worker. An injected HTTP 500 disabled
   mutations while retaining the rows. Recovery matched expanded. See
   WR-T009 for real mixed operations, preserved resources and retry.
3. Event refresh initially lost keyboard focus when GTK disabled Stop.
   The table now restores the same widget after refresh. Before and after
   matched pixel for pixel on scrolled web-1 Stop and on the api-1 menu
   button during search. External removal moved focus to grafana's name.
   Enter inspected its full ID. The fixture received no mutation.

Relative to 01, the app keeps its name and native controls, alphabetical
projects, service-ordered full names, monochrome cubes, amber mixed counts
and a fixed Standalone heading. Eligible project commands remain visible.
Ports are text and ID details are available on demand. Bulk selection and
per-row CPU and memory are excluded. Search shortcut, additional routes and
Run await their functional tasks. Project names toggle until WR-T023.

Build, rustfmt, strict all-target Clippy and 56 library tests passed.
Xvfb intermittently logged a GDK frame timing warning around popovers.
No clipping or missed menu activation was observed.
See [workload checks](../002-workload-management/evidence.md#wr-t010).

## WR-T011

[Rebuild the local Images inventory](tasks/WR-T011-images.md) · Done

1. Built offline and exercised GTK under Xvfb with a read-only variant of
   `tests/workspace_capture.py` in `/tmp/wr-coordinator/011/`. Ten Engine
   records yielded nine image rows. The stopped worker's two records shared
   an ID. Its row paired `analytics-worker:dev` and `localhost:5000/demo:v2`.
   Inspect requested the full ID and showed both tags, digest and stopped
   consumer. Unused showed only the dangling image, with no tag and size
   unavailable for the negative Engine value. A unit test covers absent size.
2. An event refresh preserved the open menu. Remove remained disabled for the
   worker, and xclip exactly matched its full sha256 ID after Copy ID.
   For the unused image the open menu disabled Remove during a synthetic
   HTTP 500 on the container list and restored eligibility after recovery.
   No mutation was attempted. WR-T012 covers real removal outcomes.
3. Inspected 1280×780, 1586×992, 960×700 and 640×640. At the smallest
   width the table keeps repository, tag, usage and actions with vertical
   scrolling. Reference 04's Registry, Pull, Run and tagging controls await
   their respective features. Build, rustfmt, strict all-target Clippy and
   all 58 library tests passed. Xvfb logged a GDK frame timing warning on
   opening the menu, with no observed disruption.

## WR-T012

[Organize image details and removal feedback](tasks/WR-T012-image-details.md) · Done

1. GTK under Xvfb at 1280×780 used only the private rootless Engine.
   A scratch image with tags `wr-t012:alpha` and `wr-t012:beta` showed
   both references, platform, label and exposed port. Copy ID matched
   `docker image inspect` via xclip. Both Remove buttons were disabled
   for a created container. Following it and activating the Images breadcrumb
   restored the `t012` filter and selected row. A synthetic exited worker
   and digest were also checked at 640×640 using the WR-T011 fixture.
2. Cancel on the second tag preserved both tags. Creating a consumer
   during confirmation blocked that same removal and preserved both tags
   on Engine readback. After removing the consumer, confirming beta
   reported an untag and left alpha. Confirming alpha reported content
   deletion and restored the filtered empty list. Captures are under
   `/tmp/wr-coordinator/012/`. No test containers or image references remain.
3. Offline locked build, rustfmt, strict all-target Clippy and 58 library
   tests passed. `RUN_DOCKER_IMAGE_REMOVAL_INTEGRATION=1 cargo test --offline --locked --test image_management`
   passed with the isolated Engine, including the second preflight,
   refreshed remaining tag, direct Engine conflict and final deletion records.
   The final preflight and Engine delete are separate requests, so another
   client could still change a tag between them.

## WR-T013

[Introduce adaptive list and detail panes for volumes](tasks/WR-T013-split.md) · Done

1. Native GTK under Xvfb with the five-volume synthetic Engine. Filtering
   by `pg` left two rows. Selected `old_pgdata` with a two-second inspection
   delay and then `storefront_pgdata` while the first request was pending.
   Both loading and completed details matched the latest selection. Removing
   that item in the fixture and refreshing cleared its details. Enter opened
   the remaining match. Filtering the active row away kept focus in Search.
2. Checked 1586×992, 1280×780 and the 1100/1099 split threshold with a
   210-character name and long mount path. The row and title ellipsized
   and the path wrapped. At 960×700 Back kept the filter and Enter reopened
   the same volume. At 640×640 the narrow list remained reachable. Separate
   wheel input at 1280×360 scrolled each side independently. Switching rows
   reset the detail position without moving the list.
3. Captures and the extended fixture are in `/tmp/wr-coordinator/013`.
   Offline locked build, rustfmt, strict all-target Clippy and 59 library
   tests passed, including unknown attachment counts and obsolete replies.
   WR-T014 covers attachment and removal checks against an isolated Engine.

## WR-T014

[Display attachments and protect volume removal](tasks/WR-T014-volume-details.md) · Done · 2026-12-15

1. WR-AC-007. Native GTK under Xvfb with the WR-T002 fixture extended
   for attachment updates. Checked Details and Inspect at 1280×780,
   compared clipboard contents with the full mountpoint, and resized
   Details to 1586×992, 960×700 and 640×640. An event added a stopped
   read-only consumer alongside the running consumer. A second run with
   only the stopped consumer retained the selected volume and disabled
   removal with a reason. The unused volume dialog warned of permanent
   loss, kept removal disabled for incorrect text and closed on Escape.
   Captures and logs in `/tmp/wr-coordinator/014`. Xvfb logged a GDK
   frame timing warning when showing the menu.
2. On the isolated rootless Engine 29.1.3 ran
   `RUN_DOCKER_VOLUME_REMOVAL_INTEGRATION=1 cargo test --offline --locked --test volume_management`.
   Confirmed a created read-only consumer, Compose label, bind exclusion,
   a conflict after a new attachment and successful non-forced removal
   of the unused volume. Inventory readback found the conflicted volume
   and confirmed the unused one was gone. Project deletion preserved its
   volume. The test cleaned up the fixtures.
3. Locked offline build, rustfmt, strict all-target Clippy and 60 library
   tests passed, including distinct IDs sharing a display name, multiple
   destinations, stopped consumers and exact confirmation text.

## WR-T015

[Rebuild the container header and tabs](tasks/WR-T015-inspection-header.md) · Done · 2026-12-15

1. WR-AC-005. Ran GTK under Xvfb against the dedicated rootless Engine
   with two storefront replicas labelled service api. Opened api-1, went
   back and opened api-2. The anchored menu explained why removal was
   disabled while running. Stopped api-2 from Inspect, cancelled its
   removal, started it again, then stopped it. Checked the full IDs with
   Docker inspect. Only api-2 was stopped. Removed both test containers.
2. WR-AC-008. Checked Overview, Logs, Stats and Inspect in the native UI.
   After scrolling Inspect, the same JSON region stayed visible through
   samples, Start and Stop. The header reflected each state and eligible
   action. The WR-T002 fixture showed the published binding 5000:5000
   and underlined Stats at 1586×992, 960×700 and 640×640. Bindings
   remain text. Only implemented commands and tabs are offered.
3. The state test `switching_replicas_and_stopping_rejects_late_observations`
   delivered obsolete replica and stream events, then a current event.
   All 60 library tests, the locked offline build, rustfmt check and
   all-target Clippy with warnings denied passed.

## WR-T016

[Structure container Overview and Inspect](tasks/WR-T016-inspect.md) · Done · 2026-12-15

1. WR-AC-008. Exercised GTK under Xvfb with a synthetic Engine based on
   the WR-T002 fixture. Checked an unhealthy running container and a
   partially populated stopped container with exit code 3 and a startup
   error. Verified two columns at 1280×780 and one at 640×640. After
   scrolling Overview and Inspect during statistics updates, screenshot
   comparisons showed only the fading scrollbar changed.
2. Searched for an environment key and verified masking in both views.
   Revealed values, hid them, then changed containers while revealed.
   Read the X clipboard with xclip and parsed the full JSON after each
   copy. Values appeared only while revealed, including during filtering.
   The new selection opened with values hidden. The synthetic secret was
   absent from captured application output.
3. The adapter test checks embedded newlines and equals signs and verifies
   debug output excludes the payload and values. All 61 library tests,
   locked offline build, rustfmt and all-target Clippy with warnings
   denied passed.

## WR-T017

[Build the shared dark log viewer](tasks/WR-T017-console.md) · Done · 2026-12-15

1. WR-AC-009, single-container portion. Ran the GTK app under Xvfb
   against a synthetic Engine based on the WR-T002 fixture. Checked
   500 timestamped records with stdout, stderr and a long UTF-8 line.
   Follow reached the tail. Scrolled back and selected text on record
   0479. The visible text area remained pixel-identical after 1,530
   more records, 30 evictions and a truncated HTTP response. The footer
   reported 2,000 retained records, 30 discarded and an interrupted
   log stream. Searching for “get” matched 1,200 records. Clear left 0.
2. Switching Follow off and replaying the same history preserved the
   selected text and viewport. A stopped container requested only
   `follow=false` and `tail=500` with both channels and timestamps.
   Checked the disabled switch and end of history at 1280×780 and 640×640.
3. Unit tests cover the UTF-8 boundary of a 1.2 MB message with a
   timestamp, truncation disclosure, clearing counters, record eviction
   and diagnostics. All 63 library tests, the locked offline build,
   rustfmt and all-target Clippy with warnings denied passed.
   Project source merging and service filtering belong to WR-T025–026.

## WR-T018

[Derive a bounded time series from container statistics](tasks/WR-T018-rates.md) · Done · 2026-12-15

1. WR-AC-010, model and stream. Synthetic samples 2 s apart with 2048 B
   deltas yielded 1024 B/s for RX, TX, reads and writes. CPU reached
   200%. Checked first sample, missing and decreasing counters, invalid
   time, zero system delta, a genuine zero rate and both eviction bounds
   (600 points and 300 s). Replacing a generation cleared history and
   late updates with a different token or container ID were rejected.
2. Added chrono with only std to parse Engine RFC 3339 collection times
   including offsets and fractional seconds. Checked missing per-device
   counters. A burst of four samples produced two UI updates, with the
   complete four-point history and correct rates on the final flush.
3. All 68 library tests, locked offline build, rustfmt and all-target
   Clippy with warnings denied passed. GTK chart and live Engine checks
   are covered separately by WR-T019.

## WR-T019

[Render accessible GTK metric cards](tasks/WR-T019-charts.md) · Done · 2026-12-15

1. WR-AC-010. Two chart tests verified 1024 B/s, a 200% CPU sample,
   one observed memory value at the right edge, a counter reset,
   separate RX and TX gaps, and clipping an older spike to the selected
   window. Gaps longer than three seconds split all curves. The common
   local time axis ends at the newest Engine sample.
2. Captured GTK under Xvfb with synthetic rates, a pause and spikes.
   Compared reference 06 at 1586×992, two columns at 1280×780 and
   one at 680×730. Checked light and dark palettes, keyboard range
   changes and Tab focus. Current values are selectable GTK labels
   with explicit accessible names. No screen reader was exercised.
3. Two dedicated fixtures on a private rootless Engine showed fresh
   CPU, memory and network samples. Block counters were unavailable.
   Tracing the GTK client's requests showed the first stats socket
   closing before the second stream opened and the second closing on
   return to the list. Removed both fixtures. All 70 library tests,
   locked offline build, rustfmt and all-target Clippy passed.

## WR-T020

[Add a read-only Networks workspace](tasks/WR-T020-networks.md) · Done · 2026-12-15

1. WR-AC-011 identity and search. Three tests cover duplicate names with
   matching ID prefixes, label and ID filters, removed selection, built-in
   names and absent Engine flags. List and inspection conversion preserve
   unknown flags. All 73 library tests, locked offline build, rustfmt and
   all-target Clippy passed.
2. Compared the GTK split view with reference 08 under Xvfb at 1280×780
   and 1586×992. Switched between two synthetic storefront_default rows,
   checked their full IDs and the second project's label, filtered by
   that label and used Back at 960×700. The filter survived. A network
   with omitted driver and scope showed Unavailable.
3. A synthetic HTTP 500 preserved the selected data with a stale warning.
   A subsequent removal cleared details and identified the missing ID
   while the other same-name network remained. An empty inventory showed
   zero. Fixture traffic contained only GET requests. The page exposes
   selection and search without management actions. Address and attachment
   inspection follows in WR-T021.

## WR-T021

[Expose network addresses and verified membership](tasks/WR-T021-addresses.md) · Done · 2026-12-15

1. WR-AC-011. The GTK view inspected a dual-stack bridge on the isolated
   rootless Engine. At 1280×780 and 960×700 the subnets, gateways and
   member addresses matched `docker network inspect`. The link opened
   `wr021-web` with the exact ID under Containers and addresses
   `10.21.0.2/24` and `fd00:21::2/64`. Removed the labelled test container
   and network and confirmed neither remained.
2. With two synthetic storefront_default networks the earlier GET finished
   last. The selected second network kept its subnet and member. A missing
   gateway and address showed Unavailable. Clicking an unverified prefix
   opened nothing. Clicking the exact member requested only its full ID.
   Captures and request logs are in `/tmp/wr-coordinator/021`.
3. All 76 library tests passed, including conversion, stale responses,
   unknown or ambiguous owners, project label ownership and exact retry
   targets. The locked offline build, rustfmt and all-target Clippy passed.

## WR-T022

[Show local Engine diagnostics in Settings](tasks/WR-T022-connection.md) · Done · 2026-12-15

1. WR-AC-012. A resolver test with a temporary Unix listener verified
   configured, environment, rootless and system precedence. Malformed
   overrides failed without fallback or disclosure. The system path was
   resolved only. No host Engine was contacted.
2. In GTK under Xvfb, the sidebar and Engine menu opened Settings at
   1280×780. The long socket wrapped at 960×700. The fixture recorded one
   handshake, inventory and event subscription across navigation.
3. Separate launches showed recovery guidance for a missing socket,
   denied access, malformed API version and a credential-bearing SSH URL.
   The URL stayed hidden. Restoring access to the private fixture and
   clicking Retry returned the same page to Connected with Engine 27.5
   and API 1.47. Captures and logs are in `/tmp/wr-coordinator/022`.
4. All 77 library tests, the locked offline build, rustfmt and all-target
   Clippy passed. Preference editing and persistence belong to WR-T030.

## WR-T023

[Open Compose projects and their services](tasks/WR-T023-project.md) · Done · 2026-12-15

1. WR-AC-013. Under Xvfb, opened collapsed and expanded projects and
   checked independent disclosure. Searching for api matched two replicas.
   The project showed all six members, including a one-off and an unknown
   service. Opening replica 2 inspected its full ID. Two Back activations
   restored Services and the filtered table. Removing a member updated
   the counts and removing the last member returned to Containers.
2. WR-AC-005. A synthetic Engine recorded the same two eligible start
   IDs from the unfiltered group and the project reached through search.
   HTTP 204 and 409 produced a partial-result banner and an inventory
   reread showing five of six running. No host Engine was contacted.
3. Compared the project heading, actions and Services tab against 03 at
   1280×780 and 960×700. A common Compose file label appeared as text.
   Captures and request logs are in `/tmp/wr-coordinator/023`.
   The locked offline build, 77 library tests, rustfmt and all-target
   Clippy passed. WR-T024 covers shared resources and WR-T025–026 cover logs.

## WR-T024

[Connect project Networks and Volumes tabs](tasks/WR-T024-relationships.md) · Done · 2026-12-15

1. WR-AC-013. Exercised the GTK application under Xvfb against an isolated
   rootless Engine. Two projects shared a network and a named volume.
   Both projects marked them shared. Alpha also displayed its own network
   and an unlabelled network. Its bind mount was absent from Volumes.
2. Opened both shared resources from Alpha with conflicting list searches.
   Each detail showed both containers. The breadcrumb returned to the
   corresponding project tab. Checked 1280×780 and the 960×700 volume tab.
3. Alpha's deletion preview listed only its labelled network. Bravo's listed
   none. Cancelled both and verified both containers still running before
   removing the isolated fixtures.
4. The adapter test covers duplicate network names, absent and replaced IDs,
   stopped containers, duplicate mounts, unresolved volumes and deletion
   scope. All 78 library tests, native build, rustfmt and strict Clippy passed.
   Captures are in `/tmp/wr-coordinator/024` on this test host.

## WR-T025

[Merge project log streams within explicit limits](tasks/WR-T025-project-streams.md) · Done · 2026-12-15

1. WR-AC-009. Three deterministic project log tests exercise the model and
   synchronizer with a simulated gateway. Nine services opened eight reads.
   A stopped replica received only finite history. A stalled read timed out
   and a failed live reader recovered on targeted retry while healthy sources
   stayed open. Membership changes removed retired streams and added a replica.
2. Equal timestamps sorted by full ID then sequence. Untimed history came
   last and live records appended in arrival order. Mixed sources retained
   2,000 records, then one oversized UTF-8 message was truncated within
   1 MiB including its timestamp and source label. Loss remained visible.
3. Switching projects during pending history closed the old channel.
   A stale clear request did not affect the new selection. Dropping the
   receiver released the remaining live reader. The Engine follow request
   resumes from a whole-second cursor and skips the replayed timestamp prefix.
   Docker supplies no unique log record ID, so a new record with precisely
   the same timestamp as the cursor can be indistinguishable from replay.
4. All 81 library tests, the locked offline build, formatting and strict
   all-target Clippy passed. WR-T026 covers the GTK and Engine exercise.

## WR-T026

[Add service filtering and follow to project Logs](tasks/WR-T026-project-console.md) · Done · 2026-12-15

1. WR-AC-009. Ran GTK under Xvfb at 1280×780 and 960×700 against an
   isolated rootless Engine. The Compose-labeled project had one web
   container and two API replicas. History was ordered by timestamp with
   colored service and replica labels. After scrolling up, the same API
   sample remained visible at the top after selecting API and searching
   for the first replica’s message. Clear removed history and live rows resumed.
2. A temporary Unix socket relay counted actual Engine follow requests.
   All services opened three streams and selecting API left two. Severing
   one connection showed an incomplete warning and a source-specific
   Retry. Retry reopened just that stream and retained the interruption
   warning. Turning Follow off closed both streams, turning it on opened
   two, stopping one replica left the other producing output, and switching
   to Services closed the last connection. Removed the three fixtures by ID.
3. A separate synthetic Engine with nine stopped replicas served 350
   records per requested source. GTK requested eight histories and reported
   2,000 retained records, 800 discarded and one skipped source. WR-T025
   exercises the independent 1 MiB limit. All 82 library tests passed,
   including the new partial coverage and recovery test. The locked
   offline build, formatting and strict all-target Clippy passed.

## WR-T027

[Link resource counts and Compose projects from Overview](tasks/WR-T027-overview.md) · Done · 2026-12-15

1. WR-AC-014. Captured the native GTK application in Xvfb at 960×700,
   1000×700, 1280×780 and 1586×992. The read-only synthetic Engine from
   `tests/workspace_capture.py` opened on Containers. Opened Overview and
   followed all four cards to their inventories. Totals matched 8 containers
   (6 running), 8 images, 5 volumes and 0 networks. Opened storefront from
   the table, verified its Services page and returned through Overview.
2. A fixture variant reported linux/amd64, 5 networks, duplicate image and
   volume entries, and three running storefront containers across two services.
   GTK displayed the platform, 5 networks on both pages, unchanged unique
   image and volume counts, and 2 services with 3 running. The mixed project
   used the shared Start action and the fully running project used Stop.
   Restart belongs to WR-T038. No lifecycle mutation was issued.
3. A failed container refresh kept the totals, labeled the card and project
   table stale and disabled mutations. The next update restored them.
   A separate failed initial volumes request displayed an unavailable count
   while the other totals remained visible. All 84 library tests passed,
   including the new freshness checks, along with formatting, the locked
   offline build and strict all-target Clippy. WR-T028 and WR-T029 cover
   recent events and storage usage separately.

## WR-T028

[Retain recent local events for Overview](tasks/WR-T028-events.md) · Done · 2026-12-15

1. WR-AC-014. Five event tests passed with `cargo test --locked --offline --lib event`.
   Replaying the same event adds no row. Distinct nanoseconds and distinct
   secondary actors in one second survive. Unknown command text, unsafe names
   and arbitrary attributes were absent from the retained data. After 150 events
   the ring held records 50–149 and exposed 149–146 newest first.
2. The synchronizer test counted one initial container read and one debounced
   refresh for 150 events. Changing the test socket cleared history and an old
   generation event was rejected. History resets on each connection generation,
   including reconnects, so replacing an Engine behind one path is safe.
3. Captured the native GTK Overview at 1280×780, 1586×992 and 960×700 under
   Xvfb with a temporary variant of `tests/workspace_capture.py`. The empty
   card filled with four named rows and relative times from six synthetic
   events including a replay. Removing a container with no name attribute
   showed its ID, reduced the inventory from eight to seven and kept the
   history visible. The server saw one event subscription throughout.
   The card shares the summary row with the forthcoming WR-T029 usage card.
4. Offline locked build, formatting check and strict all-target Clippy passed.

## WR-T029

[Report measured resource usage and volume sizes](tasks/WR-T029-disk.md) · Done · 2026-12-15

1. WR-AC-014. Compared GTK under Xvfb with the isolated rootless Engine
   29.1.3 API 1.52 verbose disk report. Images used 759,984 bytes, exclusive
   build cache 628 bytes and the disposable local volume 0 bytes. Overview
   displayed 760.6 KB measured and the volume row displayed 0 B. Removed
   the labeled test volume. The bar shows shares of these categories only.
   No capacity is inferred. Older replies without the category fields
   exposed by Bollard show unavailable measurements.
2. First Overview visit or explicit refresh starts one cancellable read per
   connection at a time. Measurements expire after five minutes or on
   image or volume events. Expiry never initiates a read. An 18-second
   synthetic response timed out after 15 seconds while inventory refreshed
   and events remained visible. Reopening Overview and refreshing during
   the pending request issued only one GET /system/df in total.
3. Captured synthetic GTK at 960×700, 1280×780 and 1586×992. Keyboard
   selection from Review cleanup opened Unused images (0 of 8) and
   is:unattached volumes (4 of 5). Repeated visits used one usage request.
   The server recorded reads only and no prune request.
4. Library tests cover overlapping image layers, shared cache exclusion,
   a missing cache record, unknown and measured volume sizes, suppression
   of incomplete totals and coalescing. All 88 library tests passed along
   with the locked offline build, formatting and strict all-target Clippy.

## WR-T030

[Test and persist a local Unix socket preference](tasks/WR-T030-local-settings.md) · Done · 2026-12-15

1. The local preferences file is `$XDG_CONFIG_HOME/native-docker-desktop/settings.json`
   with a fallback under `$HOME/.config`. Saving validates the candidate through
   the gateway, syncs and atomically replaces a private file, then activates
   that gateway. Reset stages discovery for Save and preserves auto-connect.
2. Ran GTK under Xvfb at 1280×780 and 960×700 against a synthetic Unix
   Engine with temporary HOME and XDG config. Testing a missing socket kept
   the current connection visible. Cancel restored discovery. A successful
   probe through an alias issued only version and ping reads. Save changed
   the effective source to Configured and refreshed the inventory.
3. Restarted with auto-connect off and asserted the fixture received no
   requests before Connect. Connect used the saved socket. Reset followed
   by Save restored DOCKER_HOST and wrote a null socket with auto-connect
   still off. Captures and fixture log are in `/tmp/wr-coordinator/030`.
4. All 90 library tests passed, including remote and relative path rejection,
   failed persistence, stale generation rejection and event history isolation.
   The locked offline build, formatting and strict all-target Clippy passed.
   Appearance is tracked in WR-T031.

## WR-T031

[Add system, light and dark appearance preferences](tasks/WR-T031-appearance.md) · Done · 2026-12-15

1. WR-AC-012. Ran the GTK application with Xvfb, isolated HOME and XDG
   configuration, a private D-Bus session and a synthetic Unix Engine.
   Previewed Dark, saved it and restarted on a light desktop. Previewing
   Light and pressing Cancel restored the saved Dark choice.
2. An invalid appearance fell back to System on a dark desktop. Saving
   Light, restarting and saving System preserved the configured socket and
   disabled auto-connect. The fixture recorded zero requests for these two
   launches. Checked the WR-T030 settings file after each save.
3. In System mode, changing the isolated GNOME color scheme while viewing
   Logs and Stats updated the shell and charts live. Log text stayed readable.
   High contrast retained a visible keyboard outline through the Light and
   Dark choices. Cancel restored System. Checked 1280×780 and 960×700.
   Captures are under `/tmp/wr-coordinator/031`.
4. The locked offline build, 91 library tests, strict all-target Clippy and
   `cargo fmt --check` passed. Tests include missing, unknown and mistyped
   appearance values alongside a configured socket and disabled auto-connect.

## WR-T032

[Open local resources from Ctrl K](tasks/WR-T032-search.md) · Done · 2026-12-15

1. WR-AC-015. Exercised the native GTK window under Xvfb with a private
   synthetic Unix Engine and a request log. The header button and Ctrl K
   opened the same local search. Typing and arrow navigation issued no
   requests. Escape restored the Containers filter and caret, so typing
   `i` extended `ap` to `api`.
2. Selected the storefront project among similar names, a container by
   `0b0b`, nginx by its alpine tag, the second of two pgdata volumes, and
   mynetwork. Verified the detail screens and request paths. Separate
   volume and network filters stayed intact when opening an excluded
   resource, including after an inventory update.
3. Removed grafana from the fixture and delivered a destroy event while
   its result was selected. Enter showed a disappearance notice and left
   the current network open. No replacement was inspected.
4. All 92 library tests passed, including service matching, duplicate
   prefixes, removal and connection generation checks. Locked offline
   build, rustfmt and all-target Clippy with warnings denied passed.

## WR-T033

[Verify keyboard, contrast and responsive behavior](tasks/WR-T033-accessibility.md) · Done

1. Ran the native application on Xvfb with keyboard input and a private
   synthetic Engine. [The acceptance script](../../../tests/workspace_accessibility.py)
   walks the application's AT-SPI tree, tabs to controls by name, and records
   the role, name and focus alongside each screenshot. All nine combinations
   of light, dark and high contrast with 960 × 700, 1280 × 780 and 1586 × 992
   passed the checks for 29 states each. Used Adwaita Sans 14 and long socket,
   container, repository, volume and network names throughout. The requested
   sizes held. Inspected sample screenshots at each size and theme.
2. F9 and Tab reached Overview, Containers, Images, Volumes, Networks and
   Settings. Enter opened the project and all four tabs, container and all
   four tabs, image details, both resource splits and their Inspect tabs,
   and Appearance. Ctrl K opened search and typing `zz` showed the empty
   state. The tree contained the latest values for all six chart series.
   The narrow rail opened as an overlay and narrow resource details showed
   Back. Long logs and JSON remain scrollable.
3. Before the fix, collapsing the rail moved keyboard focus out of an open
   menu to Show navigation. After the fix the same Remove menu item kept
   focus through resizing across the breakpoint and refreshing inventory
   in both directions. The mailpit confirmation focused Cancel. Escape
   restored the menu button. A synthetic HTTP 500 produced a named stale
   inventory alert. Keyboard Retry restored the Start action and cleared
   the alert. Separately opened and escaped the image, project and volume
   confirmations at 1280 × 780 in high contrast. Image and project focused
   Cancel. Volume focused the named exact-name field.
4. Fixed unnamed searches and output fields, added named status and alert
   roles, and showed network member state and unhealthy container state as
   text. High contrast now disables the log text colors that previously
   placed pale timestamps, services and streams on white. GDK logged
   `gdk_frame_timings_submitted() called on submitted frame` during popup
   interactions on Xvfb. No GTK critical error or failed check resulted.
   Real Engine interruption and stream recovery are covered by WR-T034.
5. Locked offline build, rustfmt, all-target Clippy and 92 library tests passed.
   Screenshots, accessibility trees and run logs were saved outside the
   checkout under `/tmp/wr-coordinator/033/check-*` and `dialogs/`.

Replay from the repository root with Xvfb, X11 utilities, Pillow, PyGObject
and AT-SPI 2 installed. The private D-Bus session starts its own registry.

```bash
cargo build --locked --offline
cargo fmt --check
cargo clippy --locked --offline --all-targets -- -D warnings
cargo test --locked --offline --lib
out=$(mktemp -d)
for theme in light dark contrast; do
  for size in 960x700 1280x780 1586x992; do
    (
      export ADW_DEBUG_COLOR_SCHEME=prefer-light ADW_DEBUG_HIGH_CONTRAST=0
      if [ "$theme" = dark ]; then export ADW_DEBUG_COLOR_SCHEME=prefer-dark; fi
      if [ "$theme" = contrast ]; then export ADW_DEBUG_HIGH_CONTRAST=1; fi
      xvfb-run -a -s '-screen 0 1650x1050x24' dbus-run-session -- bash -c '
        export AT_SPI_BUS_ADDRESS=$DBUS_SESSION_BUS_ADDRESS
        /usr/libexec/at-spi2-registryd &
        exec python3 -B tests/workspace_accessibility.py "$@"
      ' -- "$out/$theme-$size" --size "$size"
    ) || exit 1
  done
done
```

## WR-T034

[Exercise live refresh, memory bounds and failure recovery](tasks/WR-T034-resilience.md) · Done

1. Ran [the resilience test](../../../tests/workspace_resilience.py) on
   Linux 7.3.0-15, GTK 4.24.1, libadwaita 1.10.0 and rootless Docker
   Engine 29.1.3 with VFS. The debug binary ran on Xvfb at 1280 × 780 with
   Cairo and AT-SPI. A private Unix relay forwarded reads, counted open
   streams by API path and rejected writes. Only the application's Engine
   connection was interrupted. The daemon remained running so the fixture
   could change independently.
2. The first interruption exposed a green Following indicator after all
   three streams closed. The inspector now marks retained output incomplete,
   disables Follow and labels stats as no longer live. Failed retries to
   the same endpoint now keep the prior snapshot until a successful
   handshake. Verified both tabs during the outage. After restoring the
   connection, the new inventory showed the external rename, removed the
   old row and enabled Stop within
   0.728 s. A second rename via the Engine appeared in 0.324 s.
3. Injected HTTP 500 separately on container and network inventory. Stale
   containers remained visible with Stop disabled. A network failure
   warned about project cleanup while Stop stayed available. Retry cleared
   both alerts. The relay saw no mutation requests.
4. Eight concurrent workers created 512 stopped containers in one project
   in 0.685 s. The full count appeared 0.231 s later alongside two running
   containers, with three container inventory requests during that interval.
   Eight alternating opens checked the selected ID on the stats and log
   requests and the selected marker in the displayed text. Peak counts were
   one event, one stats and one following log stream. Only events remained
   after each return to Containers. All streams closed during interruption
   and on application exit.
5. The busy fixture printed 251 lines per second. Retained output held at
   2,000 records while discarded records increased from 6 to 759 in
   approximately three seconds. GTK process RSS was 160,332 KiB before the
   first selection, 237,056 KiB after the burst and 246,864 KiB at peak
   (`/proc/PID/status`, VmHWM). This measures the test interval only.
   Removed the 514 labeled fixtures by full ID. The before and after
   container, image, network and volume inventories matched.
6. Build, formatting, all-target Clippy and 92 library tests passed.
   Screenshots and measurements are under `/tmp/wr-coordinator/034/`.

Replay using a dedicated rootless Engine under `/tmp/wr-eng.*` with
`WR_ENGINE_DIR` set to its directory, `DOCKER_HOST` set to its
`unix://$WR_ENGINE_DIR/engine.sock`, and data root `$WR_ENGINE_DIR/data`.
The local `wr-fixture:local` image prints its argument followed by a sample
counter once per second. Use the same desktop test dependencies as WR-T033.

```bash
cargo build --offline --locked
cargo fmt --check
cargo clippy --offline --locked --all-targets -- -D warnings
cargo test --offline --locked --lib
xvfb-run -a -s '-screen 0 1650x1050x24' dbus-run-session -- bash -c '
  export AT_SPI_BUS_ADDRESS=$DBUS_SESSION_BUS_ADDRESS
  /usr/libexec/at-spi2-registryd &
  exec python3 -Bu tests/workspace_resilience.py "$@"
' -- "$(mktemp -d)"
```

## WR-T035

[Converge the redesign and record acceptance](tasks/WR-T035-acceptance.md) · Done · 2026-12-15 · working tree based on `55749b1`

### Core acceptance matrix

Each number identifies both WR-FR and WR-AC in the [core specification](spec.md).
The linked task entries distinguish model, synthetic GTK and live Engine checks.

| Pair | Contract checked | Evidence |
| --- | --- | --- |
| 001 | Identity, local socket and mutation scope | [001](evidence.md#wr-t001), [022](evidence.md#wr-t022). Gateway and Bollard writes cover container start, stop and removal, project network cleanup, image and volume removal. |
| 002 | Stable navigation and focus | [002](evidence.md#wr-t002)–[004](evidence.md#wr-t004). Zero drift across socket lengths and destinations. |
| 003 | Back, missing selection and stale categories | [005](evidence.md#wr-t005), [006](evidence.md#wr-t006). Filter and position survived, failures retained the target and Retry. |
| 004 | Grouping, filters and unique identity | [007](evidence.md#wr-t007), [008](evidence.md#wr-t008), [010](evidence.md#wr-t010). Eight rows after refresh and six running. |
| 005 | Confirmations, project scope and partial retry | [009](evidence.md#wr-t009), [015](evidence.md#wr-t015), [023](evidence.md#wr-t023). Cancel preserved targets and retry skipped a same-name replacement. |
| 006 | Immutable image rows and exact references | [011](evidence.md#wr-t011), [012](evidence.md#wr-t012). Stopped consumers blocked removal. Untag and content deletion produced distinct outcomes. |
| 007 | Adaptive volume selection and attachments | [013](evidence.md#wr-t013), [014](evidence.md#wr-t014). Late details ignored, exact-name check and new attachment conflict verified. |
| 008 | Tab continuity, redaction and replica changes | [015](evidence.md#wr-t015)–[017](evidence.md#wr-t017), [019](evidence.md#wr-t019). Search and copy respected reveal state. Selection discarded previous samples. |
| 009 | Bounded logs and incomplete sources | [017](evidence.md#wr-t017), [025](evidence.md#wr-t025), [026](evidence.md#wr-t026). Eight sources, 2,000 records, 1 MiB, individual retry and stream closure. |
| 010 | Selected statistics and readable values | [018](evidence.md#wr-t018), [019](evidence.md#wr-t019). 1,024 B/s over two seconds, 200% CPU and gaps after resets. |
| 011 | Exact network membership and optional addressing | [020](evidence.md#wr-t020), [021](evidence.md#wr-t021). Duplicate names and ambiguous IDs did not redirect navigation. Dual-stack addresses matched the Engine. |
| 012 | Connection testing and saved preferences | [022](evidence.md#wr-t022), [030](evidence.md#wr-t030), [031](evidence.md#wr-t031). Failed test, restart, auto-connect, reset and preview cancellation verified. |
| 013 | Services and shared resources | [023](evidence.md#wr-t023), [024](evidence.md#wr-t024). Back restored context and deletion excluded external resources. |
| 014 | Counts, events and measured usage | [027](evidence.md#wr-t027)–[029](evidence.md#wr-t029). Stale and unknown counts distinguished, history isolated and shared storage excluded from double counting. |
| 015 | Local search and target revalidation | [032](evidence.md#wr-t032). Escape restored focus and a vanished hit opened no substitute. |
| 016 | Keyboard access and connection recovery | [033](evidence.md#wr-t033), [034](evidence.md#wr-t034) and the rerun below. The private relay interrupted all streams. Fresh rows and actions returned and exit closed all observers. |

### Visual comparison and remaining release work

Compared the [eight core references](research.md) with the wide light captures
and the open Images menu from WR-T011. All pages retain the Native Docker Desktop
name, GTK focus and window controls. The rail collapses at narrow widths.
Text, native controls and symbolic icons adapt to theme and font settings.

| Reference | Core behavior and intentional differences |
| --- | --- |
| 01 | Alphabetical projects initially collapsed, Standalone last. Port bindings are text. Row samples and selection follow in 036–037, Run in 044–046. |
| 02 | Connections and Appearance expose working local settings. No empty General tab. Profiles and terminal follow in 053–054. |
| 03 | The console labels replicas and reports incomplete sources. Follow controls streaming. Restart, export and authorized Compose file viewing follow in 038–040. |
| 04 | Local image menu offers Inspect, Copy ID and eligible removal. No image batch selection. Registry, tags, push and Run follow in 041–046. |
| 05 | The split pane shows attachment counts and measured sizes when available. Create, Files and export follow in 049–050. |
| 06 | The charts plot observed samples with gaps. No invented history or clickable port assumptions. Restart, terminal and Files follow in 038 and 054–055. |
| 08 | Network IDs distinguish duplicate names. Only verified members link to containers. Creation and attachment changes follow in 051–052. |
| 10 | Overview uses measured shares without assuming a quota, session events and a review link to filtered lists. No global prune. Restart follows in 038. |

References 07 (Builds, 047–048) and 09 (Run, 044–046) belong to the
[approved extensions](tasks/extensions.md). All 20 extension tasks were pending
at this checkpoint in the same release. Repeat the matrix after WR-T055.
R7 retains independent release checks including diagnostics export,
daemon restart, packaging and installation.

### Verification at WR-T035

1. Ran all six [plan commands](plan.md) with `--offline` on Cargo build,
   Clippy and test commands. Formatting, strict all-target lint in both
   configurations, 70 headless and 92 default library tests, integration
   harnesses, doc tests and the native debug build passed.
2. On the dedicated rootless Engine 29.1.3, ran the opt-in commands below.
   All three passed. Repeated inventory with eight uniquely labelled fixtures
   from `wr-fixture:local`, six running and two created, split between two
   Compose projects and three standalone containers. Eight distinct IDs
   yielded eight rows. Removed these fixtures by full ID. Sorted container,
   image, volume and network inventories matched the baseline after each run.
3. Repeated the [WR-T033 commands](evidence.md#wr-t033) with separate Xvfb displays.
   All 261 synthetic GTK captures passed AT-SPI and size assertions across
   the nine size and theme combinations. Long names, enlarged text, menu
   focus across refresh, Cancel, failure and Retry were included. The Xvfb
   portal and GDK frame timing warnings did not prevent the checks.
   Captures and run logs are under `/tmp/wr-coordinator/035/` on the test host.
   The live interruption and resource measurements are from WR-T034.
4. Checked task metadata, links and dependencies. All 55 IDs were unique
   and acyclic. WR-T035 transitively includes all 34 earlier tasks.
   The tasks cover all 36 requirement and acceptance pairs and ten references.
   `git diff --check` passed.

Run the fixture tests only with `DOCKER_HOST` set to the dedicated test
Engine's Unix socket and the CLI targeting that same Engine.

```bash
RUN_DOCKER_INTEGRATION=1 RUN_DOCKER_IMAGE_REMOVAL_INTEGRATION=1 \
  RUN_DOCKER_VOLUME_REMOVAL_INTEGRATION=1 cargo test --offline --locked \
  --test engine_inventory --test image_management --test volume_management -- --nocapture
```

## WR-T036

[Sample CPU and memory for visible rows](tasks/WR-T036-row-metrics.md) · WX-AC-036 passed on 2026-12-15

Containers and project Services sample mapped, intersecting running rows only.
Bollard uses `stream=false&one-shot=true`. Four requests can run concurrently,
with one per ID, two seconds between starts and a four-second timeout. The
sampler reuses inspection counter math and formatting. Missing fields, the
first CPU interval, failures and readings aged ten seconds show dashes.
Stopped rows omit metrics. Leaving the viewport drops outstanding work.

1. In native GTK under Xvfb with 120 synthetic running containers and delayed
   responses, initial requests covered rows 000–011 including the partial row.
   Scrolling to 119 reached four concurrent requests, no duplicate in-flight ID
   and a minimum observed repeat interval of 2.021 seconds. Opening Images
   stopped requests for the 2.2-second observation. Separate captures at
   960×700, 1280×780 and 1586×992 exercised grouped rows and a stopped row.
2. The keyboard matrix verified 29 captures, including the same API service's
   row and selected Stats view at 1.8% CPU and 146 MiB. The selected stream
   retained network and block I/O rates. See `tests/workspace_accessibility.py`.
3. `sync::row_stats` tests switched gateway generations with a pending read,
   checked cancellation, old sample rejection, expiry and the request budget.
   The endpoint switch used test gateways. No live daemon was needed.
   Offline locked build, 94 library tests, formatting and all-target Clippy
   with warnings denied passed.

## WR-T037

[Add bulk selection for permitted lifecycle actions](tasks/WR-T037-selection.md) · Verified 2026-12-15

1. Native GTK under Xvfb with AT-SPI and a synthetic Engine at 960×700
   (`tests/workspace_bulk.py`) selected three matching rows. Clearing search
   collapsed analytics and left grafana checked with a mixed header. Selecting
   all visible rows then offered one start and two stops.
2. The start review showed mailpit and its full ID with Cancel focused.
   A destroy event removed mailpit and disabled confirmation. Escape submitted
   nothing. The next review listed grafana and registry. Exactly the two reviewed
   stop paths received POSTs, with synthetic HTTP 204 and 404 outcomes. The
   Engine inventory was read again and Details identified each result by full ID.
3. The domain test additionally covered busy, dead, stale and same-name
   replacement rows. All 95 library tests, the 29-capture keyboard matrix,
   locked offline build, formatting and all-target Clippy with warnings denied
   passed. No live daemon was mutated. No bulk deletion or image checks were added.

## WR-T038

[Add restart for existing containers and groups](tasks/WR-T038-restart.md) · Verified 2026-12-15

1. On a private rootless Engine,
   `RUN_DOCKER_RESTART_IMAGE=wr-fixture:local cargo test --offline --locked --test restart`
   ran three isolated containers. After taking the initial snapshot the test
   stopped one and removed another. The first container restarted with a
   changed start time. The others returned separate failures. The refreshed
   inventory showed running, exited and absent respectively. Cleanup left
   no test containers.
2. GTK under Xvfb with AT-SPI at 960×700 and a synthetic Engine
   (`tests/workspace_bulk.py`) reviewed the mixed analytics project from
   Overview. Only the running member appeared with its full ID and the
   interruption warning. Cancel had focus and Escape issued no mutation.
   A separate list check removed the reviewed member during confirmation
   and saw the stale warning. The existing bulk lifecycle checks passed.
3. The 29-capture keyboard matrix, 95 library tests, locked offline build,
   formatting and all-target Clippy with warnings denied passed. The Engine
   offers no atomic running-state precondition between inspect and restart.
   The client rechecks immediately before sending the request.

## WR-T039

[Export selected logs on explicit request](tasks/WR-T039-export-logs.md) · Passed

1. Under Xvfb with AT-SPI and a synthetic Engine,
   `tests/workspace_log_export.py` at 960×700 reviewed 6 of 15 project
   records, canceled the review, reviewed 2 of 5 container records and
   canceled the file chooser. Neither cancellation created a file. Saving
   then produced exactly the expected stdout and stderr lines. The test
   uses the in-process GTK chooser via `GDK_DEBUG=no-portals`.
2. `xvfb-run -a cargo test --offline --locked --lib export_freezes -- --ignored`
   checked eviction, truncation notices, project labels, case-insensitive
   filtering, frozen text after live changes and redacted buffer Debug output.
   The 97 ordinary library tests passed, including denied writes, private
   permissions, existing files and symlink conflicts. No diagnostic exporter
   exists yet. The export path uses no diagnostic message or tracing payload.
3. Locked offline build, formatting and all-target Clippy passed. The
   29-capture keyboard matrix passed at 1280×780 with resize to 960×700.
   A separate narrow-first run missed Cancel focus in the removal dialog.
   The Xvfb focus helper now skips small utility windows when locating dialogs.

## WR-T040

[Show a user-authorized Compose file](tasks/WR-T040-compose-file.md) · Passed

1. At 960×700 under Xvfb and AT-SPI, `tests/workspace_compose_file.py`
   confirmed that selecting a local file displayed its path and literal
   variable and command text in a non-editable GTK view. Cancel retained
   that selection. Leaving the tab cleared it. A 262,145-byte selection
   showed the limit and no partial text. The test used GTK's in-process
   picker with `GDK_DEBUG=no-portals`.
2. An inotify watch on an existing, misleading path shared by all project
   labels recorded no opens. The synthetic Engine received no POST or
   DELETE calls. Reader tests also checked missing files, directories,
   symbolic links, invalid UTF-8, NULs and the exact 256 KiB boundary.
3. All 30 keyboard captures passed at 1280×780 with resize to 960×700.
   Locked offline build, 99 library tests, formatting and all-target
   Clippy with warnings denied passed. One display-specific library test
   remained ignored in the ordinary run.

## WR-T041

[Browse a registry and pull an image](tasks/WR-T041-registry.md) · Passed

1. At 960×700 under Xvfb and AT-SPI, the actual GTK client browsed the
   disposable Distribution catalog at `127.0.0.1:51354`, listed tags for
   `wr-fixture`, cancelled a review with Cancel focused, reopened it and
   pulled only `wr-fixture:local` from that registry. The refreshed image
   and inspection both showed ID `sha256:6540903da2ae347db0e4f0e87bbf25067bc35f8f385955a3b76b46ea69c13837`.
   The fixture layer was already cached.
2. Both tests in `tests/registry_pull.rs` passed. The opt-in test used
   `RUN_DOCKER_PULL_FIXTURE_PORT=51354` and the isolated rootless Engine's
   network namespace so the stalled listener shared its loopback. It
   checked missing tags, cancellation after the Engine opened a connection,
   successful pull and rejection of an existing local tag. A separate local
   HTTP 401 challenge verified anonymous requests and redacted errors.
   Removed the pulled local tag only and left the disposable registry running.
3. Two focused unit tests, the 31-capture enlarged-text accessibility matrix
   starting at 1280×780, offline locked build, formatting and all-target
   Clippy with warnings denied passed.

## WR-T042

[Tag a local image](tasks/WR-T042-tag.md) · Verified 2026-12-15

1. On the isolated rootless Engine, opened the GTK image menu using the
   keyboard, entered an invalid leading hyphen and then reviewed and added
   `wr42:gui`. The table and inspection showed both aliases on the original
   `wr-fixture:local` image. Captures are in `/tmp/wr-coordinator/042/`.
2. `RUN_DOCKER_TAG_FIXTURE=1 cargo test --offline --locked --test image_tag`
   rejected an obsolete generation, added `127.0.0.1:51354/team/wr-t042:RC_1`,
   rejected attempts from both the same and a different ID, and verified
   both source identities. Docker inspection confirmed both new aliases
   on `6540903da2ae`. Removed just those aliases. No upload occurred.
3. The 32-capture enlarged-text accessibility matrix including tag dialog
   cancellation passed. Offline locked build, formatting and all-target
   Clippy with warnings denied passed. Library tests passed (101, one ignored).
   Other clients can race the occupancy check as documented in the contract.

## WR-T043

[Push an exact image reference](tasks/WR-T043-push.md) · Verified 2026-12-15

1. The GTK client at 960×700 on the private rootless Engine reviewed
   `127.0.0.1:51354/team/wr43:gui` with Cancel focused. Pressing Enter
   returned to Local. A direct registry GET still returned 404. After
   explicit confirmation, registry logs showed one manifest PUT and a
   second attempt reported the occupied tag without another PUT.
2. Independent SHA-256 of the downloaded manifest matched the displayed
   `sha256:dc0de59d8fa4cb5b6aad8ccde49a6bc6f6f33411b965a68e01f8bd1113206cf9`.
   Its configuration digest matched `wr-fixture:local` on image `6540903da2ae`.
   The opt-in `RUN_DOCKER_PUSH_FIXTURE_PORT=51354` integration test checked
   cancellation, published only `integration`, left `untouched` unpublished
   and rejected a duplicate. Removed the three local test aliases.
3. A separate local HTTP 401 challenge verified anonymous access rejection
   and redaction. No sign-in is supported. Manifest and canonical name tests
   passed. Offline locked build, formatting, all-target Clippy and library
   tests passed (103 passed, one ignored). Verified 33 keyboard captures,
   including the review, in `/tmp/wr-coordinator/043/atspi` after adjusting
   the accessible name assertion for the first sorted alias.

## WR-T044

[Define the Run container draft and validation](tasks/WR-T044-run-model.md) · WX-AC-044 passed

`cargo test --locked --offline --test run_model` passed 8 pure tests.
Covered the reference 09 preview, immutable image selection and stale
sessions, reserved names, IPv4 and IPv6 socket overlaps, invalid ports,
mounts, missing volumes, unsupported network settings and command inputs.
Verified that values, arguments and paths remain absent from previews
and draft/request debug output. Formatting, strict all-target Clippy and
the offline locked build passed. No Engine request or UI entry point was
added to the running app in this model task. WR-T045 and WR-T046 cover
the form and live submission respectively.

## WR-T045

[Build the Run container form](tasks/WR-T045-run-form.md) · WX-AC-045 passed

Exercised the native form with a test build temporarily enabling both
routes, using Xvfb, AT-SPI and a synthetic Engine. The keyboard route
from the local image menu focused the name field, validated a port,
added and removed a mount, and preserved the port and a masked variable
through all five tabs. The validated preview matched reference 09 and
redacted the variable. Removing the selected image from inventory and
refreshing replaced the preview with an accessible alert. Cancel returned
focus to Images. The fixture recorded no writes. Captures at 1280×780,
1586×992 and 960×700 are under `/tmp/wr-coordinator/045`. Repeat with
`tests/workspace_run.py` using the accessibility harness after enabling
submission. Restored the gate and checked the ordinary Containers page.
The locked offline build, eight run model tests, formatting and strict
all-target Clippy passed. WR-T046 owns submission and recovery.

## WR-T046

[Create and start a container through the Engine](tasks/WR-T046-run-submit.md) · WX-AC-046 passed

Both Run routes are enabled. The locked offline build, formatting,
strict all-target Clippy and eight run model tests passed. On the dedicated
rootless Engine, `RUN_DOCKER_RUN_IMAGE=wr-fixture:local cargo test --locked
--offline --test run_submit` raced two submissions for one name. One
started and the other failed the refreshed name check. Inspection verified
literal environment and argument values. A second container failed to
start with a nonexecutable bind source. Repairing that fixture and retrying
started the same full ID. The refreshed inventory reported running, there
were exactly two test containers, and cleanup removed both by ID.

Under Xvfb with AT-SPI, `tests/workspace_run.py` passed again with submission
enabled. `tests/workspace_run_submit.py` checked the structured image and
port payload, a synthetic HTTP 409 with input retained, repeated Enter
during creation, a failed start and an explicit retry. The fixture recorded
one rejected create, one accepted create and two starts against that exact
ID. The running row appeared in Containers. The trace-level Bollard check
found no serialized port payload in the application output.
`tests/workspace_accessibility.py` verified 33 captures starting at
1280×780. Screenshots and logs are under `/tmp/wr-coordinator/046`.

## WR-T047

[List and inspect completed builds](tasks/WR-T047-build-history.md) · WX-AC-047 passed

Recorded classic builder JSON streams in `tests/fixtures/builds` on the
dedicated rootless Engine 29.1.3 using API 1.52. Repeated the same
`wr-t047:test` tag with FROM scratch, LABEL and COPY, then added a COPY
of a missing file. The second build reused two cached steps. Removed the
test image. An unsupported builder request returned HTTP 400 before any
stream. Three journal tests cover repeated tags, distinct IDs, cache,
failure, unavailable output, an ID-only response, late messages and limits.

The GTK keyboard matrix passed 34 captures from 1280×780 including the
empty session. A separate temporary GTK build replayed the recorded
streams under Xvfb. Checked filtering, the expanded failing step, Logs,
Inspect and the 960×700 collapsed detail. Replay times measure replay,
not the original build. Evidence is under `/tmp/wr-coordinator/047`.
Locked offline build, strict all-target Clippy and formatting passed.
The production journal starts empty. WR-T048 connects build submission
and rebuild to the journal.

## WR-T048

[Start and repeat builds](tasks/WR-T048-build-execution.md) · WX-AC-048 passed

Exercised GTK under Xvfb against the isolated rootless Engine 29.1.3.
Reviewed the explicit Dockerfile and data file, built a scratch image
tagged `wr-t048:gui` and verified linux/amd64, the image ID and refreshed
tag. Rebuilt with COPY of an omitted, ignored file and saw the failed step.
A second rebuild ran the local fixture, streamed live samples and was
canceled in GTK. No intermediate container remained. The journal showed
three separate outcomes. Removed the test image. Captures and test logs
are in `/tmp/wr-coordinator/048`.

The context archive test checks exclusions, unsafe paths, link rejection
and immutability after selection. Five filtered tests passed, along with
locked offline build, strict all-target Clippy, formatting and the 34-view
AT-SPI matrix at 1280×780.

## WR-T049

[Create a named volume](tasks/WR-T049-volume-create.md) · WX-AC-049 passed

On the isolated rootless Engine, the opt-in
`RUN_DOCKER_VOLUME_CREATE_INTEGRATION=1` test in `tests/volume_management.rs`
rejected an obsolete session and duplicate submissions. Two concurrent
gateway calls for the same free name produced one verified success and
one conflict. Inspection confirmed a distinct random label on each
creation, local defaults and no Compose labels. Cleanup left no test volumes.

Under Xvfb, submitted a name from a filtered list, verified automatic
selection and inspection at 1280×780, saw the duplicate warning with
submission disabled and checked collapsed details at 960×700. The
AT-SPI matrix passed 35 captures including invalid input and Escape.
Screenshots and test logs are under `/tmp/wr-coordinator/049`.
All 15 volume unit tests, locked offline build, formatting and strict
all-target Clippy passed.

## WR-T050

[Browse volumes and download individual files](tasks/WR-T050-volume-files.md) · WX-AC-050 passed

### On-demand reader

The GTK client ran under Xvfb with a dedicated rootless Docker 29.1.3
Engine. The volume included a sparse 16 GiB file and a mode 0700 directory
owned by UID 999. Opening Files listed the root without its descendants.
Expanded two levels, previewed a configuration file, checked binary and
oversized preview warnings, collapsed and searched loaded paths, then
reopened a match. Downloaded a 64 MiB file through the chooser and verified
its bytes with `cmp` and permissions with `stat`. Canceling a 16 GiB download
after bytes reached the temporary file left no partial or destination file.
Reopened the reader and left the tab. Verified container and image cleanup.

Ran `WR_READER_FIXTURE=reader-fixture cargo test --locked --offline --no-default-features --test volume_files`
with `DOCKER_HOST` set to each of two isolated sockets (classic vfs and
containerd overlayfs). Both passed. To reproduce, on an isolated local
Engine prepare a dedicated default local volume labeled
`io.github.native-docker-desktop.fixture=volume-files` with these entries.

- `PG_VERSION` contains `17` and a newline.
- `base/1234/postgresql.conf` contains `port = 5432` and a newline.
- `base/1234/data` is a 64 MiB file.
- `pipe` is a FIFO and `link` is a symbolic link to an unavailable target.

### Earlier snapshot implementation (superseded)

Under Xvfb on an isolated rootless Engine, opened Files, read a nested
fixture, canceled the save chooser and exported both the file and a tar.
Compared both outputs with a separate read-only source read using `cmp`.
The original contents matched and both local exports had mode 0600.
Engine events for the helper showed create, archive-path and destroy,
with no start. Repeated with a symlink to /etc/passwd and a 17 MiB entry.
Both failed closed. The original tmpfs-backed test Engine denied Docker’s
read-only remount. Confirmed the error and helper removal there, then used
a disposable rootless Engine with ext4 data for successful reads. No helper
or test volume remained on either Engine.

Five focused tests passed with `cargo test --locked --offline --lib --
archive:: volume_files:: log_export::`, including traversal, special entries,
truncation, conflicts, failed writes and cancellation before commit. The
AT-SPI matrix verified 36 captures, including keyboard access to Files.
Live captures at 1280×780 and 960×700 and Engine events are under
`/tmp/wr-coordinator/050`. Locked offline build, formatting and strict
all-target Clippy passed.

## WR-T051

[Create a local network](tasks/WR-T051-network-create.md) · WX-AC-051 passed

On the disposable rootless Engine, ran
`RUN_DOCKER_NETWORK_CREATE_INTEGRATION=1 cargo test --locked --offline --test network_management`.
Verified stale session rejection, one new network, full ID selection,
a name conflict and overlapping subnet rejection. Inspection confirmed a
local internal bridge with the requested subnet, allocation range and
gateway, empty labels and no endpoints. Removed the test network by ID.

Under Xvfb, opened Create network from a filtered list, verified the
overlap and duplicate warnings disabled submission, then checked automatic
selection with the filter cleared at 1280×780 and details at 960×700.
Compared Engine IDs before and after the operation and again after cleanup.
AT-SPI verified 37 captures including the form, invalid name and Escape.
All 13 tests matching `cargo test --locked --offline --lib network`, locked
offline build, rustfmt and strict all-target Clippy passed. Logs and captures
are under `/tmp/wr-coordinator/051`.

## WR-T052

[Manage a container network attachment](tasks/WR-T052-network-links.md) · WX-AC-052 passed

Ran `RUN_DOCKER_NETWORK_LINK_INTEGRATION=1 cargo test --locked --offline --test network_management isolated_network_links`
against the disposable rootless Engine. Verified both sides of connect and
disconnect, stale session rejection, duplicate submission, external endpoint
replacement between review and confirmation, and a failed connection to an
exhausted /30. The unrelated container's network settings and target's original
bridge endpoint stayed unchanged. Removed the test resources by full ID.

Under Xvfb on the same Engine, verified review with full IDs, attachment,
row menu, disruption warning, cancellation and confirmed disconnect. Checked
1280×780 and 960×700. Matched the Connect assertion to the observed AT-SPI
button name and rechecked all 37 captures. All 14 library tests matching
`network`, locked offline build, rustfmt and strict all-target Clippy passed.
Logs and captures are under `/tmp/wr-coordinator/052`. Docker has no atomic
endpoint-ID precondition for disconnect. Avoid competing edits to that pair.

## WR-T053

[Define and activate remote connection profiles](tasks/WR-T053-remote.md) · WX-AC-053 passed

Exercised GTK under Xvfb with a synthetic local Engine and the disposable
rootless Engine through an isolated loopback OpenSSH server. Both inventories
included `storefront-web-1`. Used a temporary HOME, host key, known_hosts
and SSH agent with one disposable key. Withheld the host key to check
rejection. A missing remote socket also failed. Tests left the local
inventory active and no tunnel socket behind. Editing invalidated the
successful test. Cancel preserved the saved selection.

Verified Save and switch, Docker 29.1.3 identity, the separate remote
inventory, hidden registry tab and explicit return to local Docker 27.5.
Observed one private tunnel socket while active and none after switching
back. With SSH stopped, a saved SSH selection retried without a single
request to the listening local fixture. Removed the test container, agent
and private fixture. No user SSH settings were changed.

The library suite passed 117 tests with one ignored, including malformed
arguments, private persistence and a stale Stop with the same container ID
in both generations. Locked offline build, rustfmt, strict all-target
Clippy and 37 AT-SPI checks passed. Logs and 1280×780 and 960×700 captures
are under `/tmp/wr-coordinator/053`. Authentication requires the SSH agent.
The profile editor accepts DNS names and IPv4 addresses.

## WR-T054

[Add an interactive container terminal](tasks/WR-T054-terminal.md) · WX-AC-054 passed

Ran the GTK app under Xvfb with two labeled BusyBox containers on the
disposable rootless Engine. The Terminal tab showed the selected Engine,
ID and shell. Open terminal started an interactive /bin/sh. Verified typed
echo output, stty size changing from 22×102 to 18×92 after resizing from
1280×780 to 960×700, and exit status 7. Both Close terminal and navigating
back removed the shell from docker top. The next selection started blank
and accepted input only after another explicit open. Stopping a container
cleared the screen and disabled opening. Debug output contained none of the
test input or output markers.

Cut a private Unix socket relay during a session. The screen cleared and
input stopped. The disconnected shell survived in the container. Docker has
no exec kill endpoint, so termination after transport loss is unconfirmed
in the UI. Removed both test containers by verified full ID.

Verified all 39 AT-SPI captures including both Terminal tabs, 120 library
tests passed with one ignored, locked offline build, rustfmt and strict
all-target Clippy passed. Evidence is under `/tmp/wr-coordinator/054`.
The GTK view uses a Rust VT parser and a monochrome text grid, with no
system VTE development dependency or persistent scrollback.

## WR-T055

[Browse a container filesystem read-only](tasks/WR-T055-container-files.md) · WX-AC-055 passed

Ran GTK against the isolated rootless Engine with two labeled BusyBox
containers. Listed / on running and never-started targets, navigated to
/bin, saw sh marked as a link and rejected opening /bin/sh. Rejected
/bin/busybox above 64 KiB, previewed a short text file and verified separate
binary and missing-path messages. The sorted Docker diff remained unchanged
across a repeat. Removed both fixtures by verified ID.

The AT-SPI test in tests/workspace_container_files.py checked a synthetic
403 without exposing the raw response. It delayed a read on api, switched
to db and returned the old data after the new read. Only the current text
appeared in the non-editable view. Requests used the expected container IDs
and the fixture observed no POST, PUT or DELETE. All 40 accessibility
captures passed. The library suite passed 123 tests with one ignored,
including bounded previews, traversal, links, incomplete archives and
partial listings. Locked offline build, rustfmt and strict all-target
Clippy passed. Evidence is under /tmp/wr-coordinator/055.

## PA-007

**Passed on 2026-12-15** in the working tree based on `55749b1`. All 35 core
tasks and 20 approved extensions were implemented in order. The
[core matrix](evidence.md#wr-t035) records the first checkpoint. The entries
above record each subsequent change against the [extension contract](contracts/extensions.md).

| Reference | Additional behavior verified after the checkpoint | Evidence |
| --- | --- | --- |
| 01 · Containers | Visible samples, selection, restart and run | [036](evidence.md#wr-t036), [037](evidence.md#wr-t037), [038](evidence.md#wr-t038), [046](evidence.md#wr-t046) |
| 02 · Settings | SSH profiles, host trust, connection switching and shell selection | [053](evidence.md#wr-t053), [054](evidence.md#wr-t054) |
| 03 · Project | Restart, filtered log export and user-selected Compose snapshot | [038](evidence.md#wr-t038), [039](evidence.md#wr-t039), [040](evidence.md#wr-t040) |
| 04 · Images | Registry catalog, pull, tag, push and run | [041](evidence.md#wr-t041), [042](evidence.md#wr-t042), [043](evidence.md#wr-t043), [045](evidence.md#wr-t045) |
| 05 · Volumes | Create, browse and export | [049](evidence.md#wr-t049), [050](evidence.md#wr-t050) |
| 06 · Container | Statistics, interactive shell and read-only files | [036](evidence.md#wr-t036), [054](evidence.md#wr-t054), [055](evidence.md#wr-t055) |
| 07 · Builds | Session history, steps, submit, rebuild and cancel | [047](evidence.md#wr-t047), [048](evidence.md#wr-t048) |
| 08 · Networks | Local bridge creation and verified attachment changes | [051](evidence.md#wr-t051), [052](evidence.md#wr-t052) |
| 09 · Run | Typed inputs, preview, submit and retry by ID | [044](evidence.md#wr-t044), [045](evidence.md#wr-t045), [046](evidence.md#wr-t046) |
| 10 · Overview | Project controls with reviewed restart | [038](evidence.md#wr-t038) |

### Combined verification after WR-T055

1. Repeated all six [plan commands](plan.md) with locked, offline Cargo
   dependencies. Formatting, both strict all-target Clippy runs, 94 headless
   library tests, 123 default library tests, eight run-model tests and the
   GTK build passed. Ran the single display-only library test separately
   with `xvfb-run -a dbus-run-session -- cargo test --locked --offline --lib -- --ignored --test-threads=1`.
   It passed.
2. **Synthetic Engine, real GTK** · Repeated the [WR-T033 procedure](evidence.md#wr-t033)
   with 40 AT-SPI checks at each combination of 960×700, 1280×780 and
   1586×992 with light, dark and high contrast. All 360 passed, including
   keyboard navigation, enlarged text, long identities, refresh, menus,
   dialogs and recovery. The focused scripts in `tests/` for bulk selection,
   Compose files, container files, log export, Run and Run submission also
   passed using separate Xvfb displays and session buses. The first container
   file invocation caught the headless executable. Repeating it after the
   GTK build passed. Finish the UI build before launching GTK tests because
   headless Cargo tests also replace the executable at the same path.
   Virtual-display portal and frame timing warnings were observed.
3. **Live Engine** · Used the dedicated rootless Docker 29.1.3 Unix socket.
   Enabled the opt-in tests from WR-T035, 038, 042, 046, 049, 051 and 052
   and ran each harness with `--test-threads=1`. Nine passed across inventory,
   image removal and tagging, container restart and run, volume creation and
   removal, network creation and links. Repeated 041 and 043 against a disposable
   Distribution registry on loopback in the test network namespace. Pull,
   single-tag push and a synthetic authentication challenge passed. Repeated
   the 048 GTK build with scratch, a missing COPY source and a canceled build.
   Verified all three outcomes and removed the labeled image.
4. **Live recovery** · Repeated [WR-T034](evidence.md#wr-t034) using
   `tests/workspace_resilience.py` with its default 512-container burst.
   The 514-container run used three inventory reads for the burst. Recovery,
   external renames, stale categories and Retry passed. The relay saw no
   writes and no remaining observers after exit. The sorted resource inventory
   matched the starting state. This interrupted a socket relay while Docker
   remained running. PA-004 and package installation under PA-006 remain
   separate release checks.
5. The 55 task records have unique IDs and acyclic dependencies. All 36
   requirement and acceptance pairs and all ten references have owners.
   Local links and `git diff --check` passed. Run logs and captures are local
   to the test host under `/tmp/wr-coordinator/final`.

The [user guide](../../../README.md) lists the supported registry, build,
SSH and file access modes. A lost terminal connection can leave its process
running. Volume reads require compatible read-only archive access and may
leave a stopped helper if the Engine becomes unreachable during cleanup.
