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
- Group action results remain inspectable until dismissed or superseded by a
  new action for the same group.
- No optimistic state is presented as final Engine state.

