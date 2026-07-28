# Research 002: Workload Management

## Compose metadata

Docker Compose creates canonical labels:

- `com.docker.compose.project` on Compose-created resources;
- `com.docker.compose.service` on service containers.

Reference:
<https://docs.docker.com/reference/compose-file/services/#labels>

This metadata is sufficient for runtime grouping without parsing a Compose
file. Undocumented labels may be shown in diagnostics but are not identity
dependencies.

## Container lifecycle

The Engine API supports start, stop, and delete by container ID. Product policy
is intentionally narrower than the API: no force removal and no removal of
running individual containers.

Reference: <https://docs.docker.com/reference/api/engine/>

## Group operation limitation

Without the Compose model, the application cannot reproduce declared
`depends_on` ordering. Group start and stop therefore apply to eligible
existing members with deterministic bounded concurrency and make no
Compose-order guarantee.

## Alternatives rejected

- Grouping by generated container name: breaks with `container_name`, custom
  project names, and naming changes.
- Grouping by network attachment: unrelated containers may join the same
  network.
- Running `docker compose start/stop`: requires project configuration and a CLI
  runtime dependency.

