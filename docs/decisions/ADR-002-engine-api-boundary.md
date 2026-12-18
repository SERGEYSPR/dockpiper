# ADR-002: Direct Docker Engine API Boundary

Status: Accepted  
Date: 2026-07-29

## Context

The application must inspect and mutate an existing Docker Engine while
providing structured errors, cancellable streams, and no runtime dependency on
CLI output formats.

## Decision

Use Bollard as the Rust client for the versioned Docker Engine API over local
Unix sockets. Normalize Bollard responses behind application-owned gateway
traits and domain models.

The runtime application does not invoke `docker` or `docker compose`.

## Consequences

- Engine API compatibility and optional fields are handled in one adapter.
- Logs, stats, and events remain structured asynchronous streams.
- Compose semantics available only through CLI/configuration are out of scope.
- Test fixtures may use Docker or Compose externally, but product code may not.
- Unix sockets are the local default. [ADR-005](ADR-005-workspace-release.md) also permits an explicitly selected SSH tunnel to a remote Unix socket.

## Alternatives considered

- Parsing Docker CLI JSON: adds process and output compatibility concerns.
- Invoking Compose for project actions: requires files and semantics the product
  intentionally does not manage.
- Raw HTTP implementation: duplicates a maintained client library.

