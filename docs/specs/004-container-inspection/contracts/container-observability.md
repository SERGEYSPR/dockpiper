# Contract 004: Container Observability

## Gateway extension

```text
inspect_container(container_id) -> ContainerDetails
stream_logs(container_id, since?, follow) -> stream LogFrame
stream_stats(container_id) -> stream ContainerStatsSample
```

## Stream contract

- Streams are cancellable.
- End-of-stream is distinct from failure.
- Decode errors identify the selected container.
- No stream continues after its owner is dropped.
- A stopped container uses a finite historical log request unless follow is
  explicitly meaningful.

## Redaction contract

Automatic diagnostics exclude:

- environment values;
- raw inspect JSON;
- log records;
- registry authentication material.

