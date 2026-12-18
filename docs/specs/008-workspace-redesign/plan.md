# Workspace implementation plan

**Stack** · Rust, GTK 4, libadwaita, Relm4, Tokio and Bollard under [ADR-001](../../decisions/ADR-001-rust-gtk-relm4.md).
Relm4 0.11 uses the GNOME 44 feature set in Cargo.toml. The GTK bindings
require GTK 4.10 to expose the accessibility APIs used by the workspace.
The desktop build also requires libadwaita 1.3 and GLib 2.76 or newer.

[Ordered tasks](tasks/README.md) · [Requirements](spec.md) · [Research](research.md) · [State](data-model.md) · [Contract](contracts/workspace.md) · [Checklist](checklist.md)

## Delivery milestones

| Tasks | Demonstration | Existing behavior to recheck |
| --- | --- | --- |
| 001–006 | Reproducible baseline, themed shell and stable routes | EI-FR-001–005, EI-FR-011–014, HR-FR-001–004 |
| 007–010 | Reference 01 from search through lifecycle and recovery | WM-FR-001–020, WM-NFR-005–006, PD-AC-001–007 |
| 011–014 | Images and adaptive volume details | IM-AC-001–005, VM-AC-001–005 |
| 015–019 | Container details with logs and selected-container charts | CI-FR-001–013, CI-AC-001–008 |
| 020–026 | Networks, local diagnostics, project services and logs | EI-FR-007–014, PD-AC-002–003, CI-FR-006–011 |
| 027–032 | Dashboard, preferences, local resource search | EI-FR-002–005, EI-FR-009–014, HR-FR-002–004 |
| 033–035 | Accessibility, live recovery and acceptance | HR-AC-001–003, HR-AC-005–007 |

The sequence is a cross-feature plan for the current working tree, independent of
R7 packaging. The 20 [extensions](tasks/extensions.md) follow WR-T035 in this release under [ADR-005](../../decisions/ADR-005-workspace-release.md).
Keep the existing release milestones and their incomplete acceptance work intact.

## Implementation boundaries

- Keep widget mutation on the GTK thread. Route typed messages through the existing application component. Move view-specific formatting and controls into the corresponding view. Use shared primitives for common patterns, including the list/detail split and console.
- Preserve the keyed workload table. Reconcile image and volume lists by identity. Split inspection updates by tab and sample so a log event cannot recreate charts or reset a menu.
- Keep observations, retries, deadlines, cancellation and refresh in the synchronizer. Normalize optional Engine data in the adapter. Keep classification, usage, rates and eligibility pure. Never pass client models into GTK.
- Authorize no additional Engine mutation through WR-T035. Retain the [constitution](../../constitution.md) and existing gateway, workload, deletion, inspection, image and volume contracts. No CLI, VM, elevation, shell execution, background daemon or webview is needed.
- For WR-T050, keep a temporary reader attached while the Files tab is active. The Engine archive API would transfer directory contents recursively. Build a static Linux executable from `src/docker/volume_reader.c` so directory enumeration and descriptor-based path checks run inside a minimal container without invoking a shell or downloading an image. Use the [volume contract](contracts/extensions.md#volume-contents) for isolation and cleanup.
- Follow the [WR-T001 decisions](evidence.md#wr-t001). Ship page entries only alongside working views. New settings and optional readings must tolerate missing providers and failed persistence.

## Verification per task

Add the focused test or reproducible GTK steps before changing behavior. Use the
checks relevant to the task and run the complete set at WR-T035 and again after WR-T055 from the repository root.

```bash
cargo fmt --check
cargo clippy --locked --no-default-features --all-targets -- -D warnings
cargo test --locked --no-default-features
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
cargo build --locked
```

Record the exact targeted commands and outcomes in [evidence](evidence.md).
Check the actual GTK binary at 1586 × 992, 1280 × 780 and a proposed narrow
test size of 960 × 700. Test enlarged text, keyboard focus, light, dark and
high contrast. Include long paths, missing metadata, pending actions, open menus
and live refresh. Compare supported controls to the [reference map](research.md).

For daemon behavior, use a dedicated test Engine and unique fixture labels.
Use exact test IDs for cleanup and compare unrelated resources before and after.
Exercise reconnects and destructive cases only there. Neither synthetic inventory
nor passing unit tests demonstrate real Engine behavior. Store no secrets or raw
user logs in evidence.
