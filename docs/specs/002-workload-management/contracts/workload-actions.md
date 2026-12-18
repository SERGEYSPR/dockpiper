# Contract 002: Workload Actions

## Gateway extension

```text
start_container(container_id) -> ()
stop_container(container_id, graceful_timeout?) -> ()
remove_container(container_id, force = false, remove_volumes = false) -> ()
```

The adapter must not expose a product path that sets `force=true` or
`remove_volumes=true`.

## Coordinator contract

Input:

- action;
- immutable ordered full-ID targets;
- maximum concurrency;
- connection generation;
- cancellation token.

Output:

- exactly one `TargetActionResult` per input target;
- skipped results for targets no longer applicable after preflight;
- overall result derived from target outcomes;
- request for authoritative container refresh.

## UI contract

- A control is disabled while its target is in flight.
- An individual remove dialog displays exact container name and short ID.
- Project lifecycle and delete controls are reachable from the project row
  while it is collapsed.
- Container lifecycle/removal controls and project controls have unique
  accessible names and do not trigger row activation.
- Destructive confirmation is focused and modal; cancelling it performs no
  gateway request and returns focus to the invoking action when possible.
- Group action results remain inspectable until dismissed or superseded by a
  new action for the same group.
- No optimistic state is presented as final Engine state.

## Workspace presentation

Build group commands from the full fresh classification before display filtering.
The Standalone section and flat mode have no project actions. Preserve the
eligible controls on collapsed project rows. The primary lifecycle action
remains inline and the menu exposes other eligible actions including the
second lifecycle action for mixed groups. Keep controls, disclosure and name
activation independent. See the [workspace contract](../../008-workspace-redesign/contracts/workspace.md).

## Selected container actions (WX-FR-037)

Selection applies to container rows in the current filtered, expanded list,
including rows below the fold. The header selects all eligible rows, shows a
mixed state for a subset and clears all when checked. Hidden, busy or vanished
members lose their checks. A refresh suspends commands until inventory is fresh.
Leaving Containers or switching connections resets selection.

Show separate Start and Stop counts. Review the names and full IDs for the
chosen operation and reject a changed list at confirmation. Use the existing
coordinator, inventory refresh and per-target results. The only selected-row
operations are start and stop. Full-project commands retain their original scope.
