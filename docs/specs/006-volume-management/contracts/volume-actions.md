# Contract 006: Volume Actions

```text
inspect_volume(volume_name) -> VolumeDetails
remove_volume(volume_name, force = false) -> ()
```

Removal always supplies `force=false`. Pruning is unavailable. The
[workspace extension](../../008-workspace-redesign/contracts/extensions.md#named-volume-creation)
defines a separate operation for creating named volumes.

The caller captures and confirms the exact volume name, then refreshes volumes
and containers after every terminal response.

