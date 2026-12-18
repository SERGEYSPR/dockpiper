---
id: WR-T002
feature: 008-workspace-redesign
requirements: [WR-FR-002]
acceptance: [WR-AC-002]
depends_on: [WR-T001]
parallel: false
status: done
---

# Capture the current application with repeatable fixtures

[Task index](README.md) · [Requirements](../spec.md) · References [01](<../../../../references/Dockyard Container Management Dashboard-1.png>), [04](<../../../../references/Images workspace with open action menu-4.png>), [05](<../../../../references/Storefront_pgdata volume details-5.png>), [06](<../../../../references/Live container metrics for api-1-6.png>)

## Outcome

Reviewers can reproduce the same starting inventory at two window sizes without a live daemon.

## Expected changes

Add a private Unix-socket fixture with eight containers, six running, two projects, three standalone, eight images and five volumes. Include short and long endpoint paths. Record data, scale, theme and capture instructions.

**Files or modules**

- `tests/`
- `docs/specs/008-workspace-redesign/evidence.md`

## Verification

WR-AC-002 — Run the real GTK binary against the fixture twice at 1280 × 780 and 1586 × 992. Compare row identities, counts and rail boundaries. Check isolation from the user socket.

## Done when

Baseline captures, commands and fixture cleanup are reproducible. Record the focused checks and results in [evidence](../evidence.md#wr-t002) or the linked change.
