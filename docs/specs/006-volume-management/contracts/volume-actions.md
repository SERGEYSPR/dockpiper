# Contract 006: Volume Actions

```text
inspect_volume(volume_name) -> VolumeDetails
remove_volume(volume_name, force = false) -> ()
```

The product adapter always supplies `force=false`. It exposes no create or prune
operation.

The caller captures and confirms the exact volume name, then refreshes volumes
and containers after every terminal response.

