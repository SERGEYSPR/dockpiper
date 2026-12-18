# Workspace interaction contract

## Navigation and selection

1. Open Containers initially. The rail marks the active parent. The content header exposes the breadcrumb and native window controls. Add the search shortcut when the palette is functional.
2. Keep the shell edge stable at a given width. Split views start near one third list and two thirds detail. Collapse into list then detail before labels and actions collide. Back restores the list. When a selection disappears, clear stale content and focus the nearest valid item.
3. Render only destinations with working pages. Underline full-page tabs and use filled selection inside a detail pane. Keyboard focus is distinct from active selection.
4. Ctrl K operates on the current snapshot. Search results carry full identity and resource type. Recheck identity on activation. Escape restores the original control.
5. Every async response carries the relevant connection generation and, for selection-specific reads, a selection generation. Ignore obsolete responses even when the displayed name matches.

## Inventory and operations

- Grouped mode is the default. Sort projects case-insensitively with exact labels as tie-breakers. Preserve service, name and ID child ordering. Place standalone rows in a final distinct section with no project operations. Flat mode sorts by display name then full ID. Skip empty sections. Do not mix section identity with a project called Standalone.
- Combine text and status filters. A project match includes eligible children, a child match includes its parent. Show matching totals separately from full group counts. A project action always describes the full eligible set, even while filtered.
- Keep chevrons for disclosure and names for navigation. Until project routes ship, keep the existing name toggle operable. Lifecycle buttons and menus consume their own activation. Mixed groups expose both eligible operations. Explain unavailable actions with text.
- Preserve the contracts for [workloads](../../002-workload-management/contracts/workload-actions.md), [projects](../../003-compose-project-deletion/contracts/project-deletion.md), [images](../../005-image-management/contracts/image-actions.md) and [volumes](../../006-volume-management/contracts/volume-actions.md). Cancel closes a focused confirmation without mutation. Retain exact targets, typed volume confirmation, busy states, preservation rules and authoritative refresh.
- Keep stale rows visible and distinguish unknown counts from zero. Treat engine bindings as text unless a safe, explicit launch target is known. Show full paths and identities on demand.

## Observations and settings

- Preserve [inspection](../../004-container-inspection/contracts/container-observability.md). Compute rates using elapsed time between valid samples. Show missing data as unavailable. Provide a textual legend and latest values independently of drawing.
- For project logs allow at most eight active sources, 2,000 records and 1 MiB total retained text. Show uncovered sources and let the user narrow by service. Sort the initial history by timestamp then source ID and sequence, keeping missing timestamps in a labeled trailing group. Append live records in arrival order. Never imply complete coverage after eviction or failure.
- Usage is a separate cancellable read on explicit refresh or first opening Overview. Unavailable data must not delay inventory. No quota is implied. Only display measurements whose accounting is understood.
- Follow [endpoint precedence](../../001-engine-inventory/contracts/docker-gateway.md). Test an edited local path in isolation. Save validates it, persists the preference atomically and switches only on success. Reset restores discovery. Auto-connect off requires explicit connect at startup. A failed switch keeps the previous session and preference recoverable. Prevent a switch while mutations are running.
- On applying an endpoint change cancel obsolete work, invalidate confirmations and refresh the full snapshot. Prevent old observations and events appearing under the new endpoint. Diagnostics exclude sensitive values and raw payloads.
