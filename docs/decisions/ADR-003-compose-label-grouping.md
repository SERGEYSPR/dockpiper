# ADR-003: Compose Grouping from Canonical Labels

Status: Accepted  
Date: 2026-07-29

## Context

The product must group containers from one Compose application even when the
Compose file is unavailable.

## Decision

Classify resources using canonical runtime labels:

- `com.docker.compose.project` is the exact project identity;
- `com.docker.compose.service` is the service display identity.

Containers with no non-empty project label are standalone. A Compose container
missing a service label remains in its project with an unknown-service display.

Do not depend on undocumented working-directory or Compose-file labels.

## Consequences

- Projects created outside the GUI appear automatically.
- Running and stopped project containers group identically.
- Scaled replicas remain separate rows under the same service.
- A project exists while labelled containers exist.
- Project names differing only by case remain distinct.
- The application cannot recreate missing services or infer Compose dependency
  order without a Compose model.

## Evidence

Docker documents `com.docker.compose.project` on Compose-created resources and
`com.docker.compose.service` on service containers:

<https://docs.docker.com/reference/compose-file/services/#labels>

