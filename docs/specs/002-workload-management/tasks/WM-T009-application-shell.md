---
id: WM-T009
feature: 002-workload-management
requirements: [WM-FR-015, WM-NFR-003, WM-NFR-005]
acceptance: [WM-AC-008, WM-AC-010]
depends_on: [WM-T008]
parallel: false
status: implemented; light-theme smoke pending
---

# Introduce the application shell and Containers page

## Outcome

The application has a native, theme-aware Docker Desktop-inspired shell with a
Containers destination, compact connection status, refresh, search, and a
dedicated primary content surface.

## Expected changes

- Extract shell construction from the monolithic application module.
- Load application-owned CSS and symbolic icons through GTK resources/theme.
- Add only navigation destinations backed by implemented views.
- Preserve disconnected, loading, stale, and safe diagnostic presentations.

## Verification

Build the UI feature and smoke the shell under light/dark themes and the
minimum supported width.

## Done when

The workload page is hosted in the new shell with no dead navigation or lost
connection/refresh behavior.
