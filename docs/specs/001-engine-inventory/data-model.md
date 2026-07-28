# Data Model 001: Engine Inventory

## Identifiers

- `ContainerId(String)`: full immutable Engine container ID.
- `ImageId(String)`: immutable content ID.
- `VolumeName(String)`: exact Engine volume name.
- `NetworkId(String)`: full immutable Engine network ID.
- `ConnectionGeneration(u64)`: increments whenever endpoint identity changes.

IDs are never case-folded or shortened for identity.

## Connection model

```text
EngineEndpoint
  └── UnixSocket(path)

ConnectionState
  ├── Disconnected(reason)
  ├── Connecting
  ├── Connected(ConnectionInfo)
  └── Reconnecting(last_error, attempt)

ConnectionInfo
  ├── endpoint_display
  ├── engine_version
  ├── api_version
  ├── operating_system
  └── rootless_hint
```

## Resource summaries

`ContainerSummary` includes ID, names, image reference and ID, created time,
state, status text, health, ports, mounts, networks, and the complete labels
map.

`ImageSummary` includes ID, repository tags, digests, created time, size, and
labels where available.

`VolumeSummary` includes name, driver, mount point, created time, scope, labels,
options, and status where available.

`NetworkSummary` includes ID, name, driver, scope, internal/attachable/ingress
flags, labels, and attached endpoint IDs when available.

## Snapshot

```text
InventorySnapshot
  ├── generation
  ├── captured_at
  ├── containers: ResourceCategory<ContainerSummary>
  ├── images: ResourceCategory<ImageSummary>
  ├── volumes: ResourceCategory<VolumeSummary>
  └── networks: ResourceCategory<NetworkSummary>

ResourceCategory<T>
  ├── values
  ├── freshness: Loading | Fresh | Refreshing | Stale | Unavailable
  ├── refreshed_at
  └── last_error
```

## Container state

Known values are `Created`, `Running`, `Paused`, `Restarting`, `Removing`,
`Exited`, and `Dead`. Any unrecognized value becomes `Unknown(original)` and
remains displayable.

## Invariants

- A snapshot belongs to exactly one connection generation.
- A category failure does not erase its last successful values.
- UI components never receive Bollard model types.
- Every container returned by `all=true` exists once by full ID.
- Display shortening is a formatting operation, not stored identity.

