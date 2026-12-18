# Workspace state

| Owner | State and invariant | Invalidation |
| --- | --- | --- |
| Application | Active destination, resource identity, return origin, per-list query, filters, focus key and scroll anchor | On disappearance return to the nearest surviving parent. Clear resource state on endpoint change. |
| Workload projection | Canonical full groups plus filtered rows, disclosure state and a distinct Standalone key | Search expansion never replaces saved disclosure. Full membership drives eligibility. |
| Resource lists | Container, image and network IDs, exact project labels or volume names within an Engine generation | Keep surviving rows. Discard out-of-order inspections and verify destructive plans again through the owning service. |
| Volume files | One reader bound to the selected volume and Engine generation. Expanded folders cache metadata. Search indexes loaded files by relative path. | Refresh clears listings. Tab exit, changed selection or disconnect cancels reads, discards the preview and removes the reader. |
| Inspection | Container selection generation, active tab, per-tab viewport, hidden environment values and existing bounded logs | Clear reveal and history on selection change. Cancel on disconnect or close. |
| Charts | Timestamp, CPU percent, memory usage and limit, cumulative RX/TX and block read/write bytes, derived optional rates | Retain at most 600 points and five minutes. Reset the baseline on missing counters, restart or generation change. |
| Project logs | Project generation, source container IDs, service labels, stream channels, arrival sequence, timestamp, output and coverage | Cancel on tab exit. Reconcile added and removed replicas. Keep one shared bound for all sources. |
| Overview | Snapshot revision, category freshness, 100 sanitized events, optional usage values and observation time | Reuse the existing event feed. Clear endpoint-scoped data on switch. |
| Preferences | Optional local path, auto-connect, appearance, draft edits and last successful probe for the exact draft | Editing invalidates a probe. Cancel discards the draft and temporary appearance. Never store credentials. |
| Feedback | Operation, connection generation, target, phase, busy state, result and retry eligibility | Ignore superseded results. Keep partial failures until dismissed or replaced by a result for the same operation. |

The display model may shorten a name or ID. All commands retain the original
domain key. A membership relationship never establishes deletion ownership.
