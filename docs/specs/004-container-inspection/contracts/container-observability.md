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

## Workspace observation

CI-FR-008 limits streaming statistics to one selected running container.
WX-FR-036 uses separate cancellable one-shot reads with the same counter math. Divide checked
counter deltas by positive elapsed seconds. Missing fields, invalid intervals
and resets produce gaps. Accept multi-core CPU above 100%. Cancel obsolete
streams on selection or connection change. The [workspace contract](../../008-workspace-redesign/contracts/workspace.md)
defines a separate project log owner which opens no statistics streams.
