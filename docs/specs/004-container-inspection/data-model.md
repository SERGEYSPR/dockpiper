# Data Model 004: Container Inspection

## Details

`ContainerDetails` contains normalized identity, configuration, state, health,
exit information, ports, mounts, networks, labels, environment entries, and a
raw JSON representation held only by the details feature.

## Selection

```text
ContainerSelection
  ├── container_id
  └── generation
```

Every asynchronous details message carries both values.

## Logs

```text
LogRecord
  ├── timestamp?
  ├── channel: Stdout | Stderr | Combined
  └── text

BoundedLogBuffer
  ├── records
  ├── byte_count
  ├── max_records
  ├── max_bytes
  └── evicted_count
```

## Stats

`ContainerStatsSample` stores raw counters and timestamp. `ContainerStatsView`
stores optional CPU percentage, memory usage/limit, network receive/transmit,
and block read/write.

Missing or invalid deltas produce `None`, not zero.

Keep a previous sample and a per-selection history of at most 600 derived
points over five minutes. Each point has optional CPU percentage, memory
usage and limit, and network and block byte rates. Clear history when
selection changes. Reset counter baselines across restarts or invalid data.
