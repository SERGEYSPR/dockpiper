# Contract 001: Docker Gateway

## Purpose

Define the product-facing read and stream boundary independently from Bollard.

## Required operations

```text
resolve_endpoint(settings, environment) -> EngineEndpoint
connect(endpoint) -> ConnectionInfo

list_containers(include_stopped = true) -> [ContainerSummary]
list_images() -> [ImageSummary]
list_volumes() -> [VolumeSummary]
list_networks() -> [NetworkSummary]

subscribe_events(cursor?) -> stream DockerEvent
```

Later specifications extend the gateway with explicitly scoped mutation and
inspection contracts. Create, run, prune, and force APIs are absent.

## Event contract

`DockerEvent` contains:

- resource category;
- action;
- actor ID;
- relevant attributes;
- daemon timestamp;
- raw unknown action fallback.

Events trigger invalidation; they do not directly mutate the inventory as an
authoritative source.

## Error contract

```text
GatewayError
  ├── SocketMissing
  ├── PermissionDenied
  ├── DaemonUnavailable
  ├── UnsupportedEndpoint
  ├── IncompatibleApi
  ├── NotFound
  ├── Conflict
  ├── InvalidRequest
  ├── Timeout
  ├── StreamInterrupted
  ├── Cancelled
  └── Unexpected
```

Every error contains a safe message and an internal source chain. Messages
must not include credentials or unredacted sensitive endpoints.

## Timing contract

- Ping, list, and connect operations are finite and have explicit timeouts.
- Event subscription is long-lived and cancellation-aware.
- Cancellation prevents publishing a result after its generation is obsolete.

