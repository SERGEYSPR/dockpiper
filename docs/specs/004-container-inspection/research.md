# Research 004: Container Inspection

## Engine streams

Docker provides inspect, logs, and stats through the Engine API. Logs differ for
TTY and non-TTY containers; parsing must preserve multiplexed channels only
when present. Stats calculations depend on current and previous counters.

Reference: <https://docs.docker.com/reference/api/engine/>

## Resource policy

Opening streams only for the selected details view avoids one stats/log task per
container. A bounded deque protects long-running GUI memory, while cancellation
and generation IDs prevent stale selection updates.

## Sensitive data

Inspect responses and environment arrays may contain secrets. They are useful
for deliberate user inspection but unsuitable for automatic diagnostics.

## Alternatives rejected

- Polling `docker stats`: runtime CLI dependency and text-format concerns.
- Persisting all logs locally: unbounded storage and privacy scope.
- Background stats for every row: unnecessary daemon and CPU load.

