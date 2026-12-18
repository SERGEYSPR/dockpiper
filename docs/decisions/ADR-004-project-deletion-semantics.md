# ADR-004: Down-Equivalent Project Deletion

Status: Accepted  
Date: 2026-07-29

## Context

Deleting a Compose application in Docker Desktop corresponds to the default
resource scope of `docker compose down`: containers stop and disappear, and
Compose-created networks are removed. Named volumes and images remain by
default.

Project deletion never reads or executes a Compose file. The separate
read-only viewer in [ADR-005](ADR-005-workspace-release.md) cannot affect
deletion targets.

## Decision

Implement a down-equivalent Engine API sequence:

1. refresh and create an immutable confirmed target plan;
2. gracefully stop active project containers;
3. abort before removal if any stop fails;
4. reject membership drift requiring unconfirmed container deletion;
5. remove confirmed project containers without force;
6. remove confirmed exact-match project-labelled networks only after all
   project containers are gone;
7. retain phase-aware partial results and exact retry targets.

Never remove volumes, images, external networks, unlabelled networks, or
unrelated networks as part of project deletion.

## Consequences

- The user can delete a running project with one explicit confirmation.
- The operation resembles default Compose down without needing a Compose file.
- Dependency removal ordering from the Compose model is unavailable.
- Network conflicts remain visible if unrelated endpoints are attached.
- Newly discovered targets are never silently added after confirmation.

## Evidence

Docker documents that default `docker compose down` removes service containers,
declared networks, and the default network, while external networks and named
volumes are preserved:

<https://docs.docker.com/reference/cli/docker/compose/down/>

