# Contract 003: Project Deletion

## Gateway extension

```text
inspect_network(network_id) -> NetworkDetails
remove_network(network_id) -> ()
```

Container stop and non-forced remove operations come from contract 002.

The product gateway exposes no network create, connect, disconnect, or prune
operation.

## Planner contract

Input:

- exact project key;
- fresh container and network categories from one generation.

Output:

- immutable plan containing all exact matching labelled containers and
  networks;
- preserved-resource explanation;
- validation errors for stale or incomplete inventory.

## Executor contract

- Executes one phase at a time.
- Records every target outcome before advancing.
- Applies stop and container-removal barriers.
- Revalidates membership between stop and removal.
- Requests authoritative refresh between mutation phases.
- Emits a persisted result even when the project row no longer exists.

## Retry contract

Only failed confirmed network IDs may be retried. Before retry:

- inspect exact ID;
- confirm the same project label;
- confirm no project containers remain;
- never substitute a same-named new network.

