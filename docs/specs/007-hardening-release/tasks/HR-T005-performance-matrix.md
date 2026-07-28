---
id: HR-T005
feature: 007-hardening-release
requirements: [HR-NFR-001, HR-NFR-002, HR-NFR-003]
acceptance: [HR-AC-002, HR-AC-006]
depends_on: [HR-T001, HR-T002, HR-T003]
parallel: false
status: planned
---

# Execute long-run, performance, and desktop support matrix

## Outcome

Recorded evidence covers representative scale, bounded memory/tasks, daemon
restart, rootful/rootless sockets, Wayland/X11, and GNOME/KDE behavior.

## Expected changes

- Define and record representative inventory fixture and hardware.
- Measure startup, initial inventory, search/render, and long-run memory.
- Exercise active events, logs, stats, reconnect, and shutdown.
- Record supported desktop/session matrix without unqualified claims.

## Verification

Execute the documented matrix and attach raw summarized results to release docs.

## Done when

No orphan tasks or unbounded buffers remain and supported environments have
recorded pass/fail evidence.

