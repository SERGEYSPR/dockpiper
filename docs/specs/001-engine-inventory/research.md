# Research 001: Engine Inventory

## Resolved decisions

### Engine access

Docker Engine exposes a versioned REST API, normally over a local Unix socket.
Bollard supports local Unix connections and asynchronous API streams, so a CLI
subprocess is unnecessary.

Reference: <https://docs.docker.com/reference/api/engine/>

### Rootful security

Control of a rootful Docker socket can provide root-equivalent host capability.
The application therefore diagnoses permissions but never changes them.

Reference: <https://docs.docker.com/engine/security/>

### Rootless discovery

Rootless Docker runs the daemon within a user namespace and commonly exposes a
user runtime socket. Endpoint discovery must consider the runtime directory
before the system socket when no explicit endpoint is selected.

Reference: <https://docs.docker.com/engine/security/rootless/>

### Synchronization

An initial authoritative snapshot followed by the Engine event stream avoids
high-frequency global polling. Events are invalidation signals; a refreshed API
response remains authoritative because events may be coalesced or missed during
disconnects.

## Alternatives rejected

- Polling all categories continuously: unnecessary load and slower reactions.
- Treating events as a complete materialized state log: fragile across
  disconnects and version differences.
- Parsing `docker` CLI JSON: introduces runtime dependency and process-output
  compatibility.
- Automatically joining the `docker` group: unsafe host mutation.

## Open implementation measurements

These do not block planning and will be measured during acceptance:

- suitable event debounce interval;
- reconnect backoff cap;
- representative large-inventory fixture size;
- cold connection and initial snapshot timing.

