# Research 003: Compose Project Deletion

## Default Compose down scope

Docker documents default `docker compose down` behavior as stopping/removing
service containers and removing declared/default networks. External networks
and named volumes are preserved unless separate options are used.

Reference: <https://docs.docker.com/reference/cli/docker/compose/down/>

Docker's own getting-started guidance also states that deleting an app stack
from Docker Desktop removes containers and the network but not volumes.

Reference: <https://docs.docker.com/get-started/workshop/08_using_compose/>

## Runtime ownership signal

Compose applies `com.docker.compose.project` to resources it creates. Exact
matching provides a safer cleanup boundary than names or attachments.

Reference:
<https://docs.docker.com/reference/compose-file/services/#labels>

## Engine capabilities

The Engine API supports listing/inspecting and removing networks by exact ID.
It rejects deletion while endpoints remain attached.

Reference: <https://docs.docker.com/reference/api/engine/>

## Selected safety behavior

The workflow uses a stop barrier before any deletion. This is stricter and more
predictable than attempting all later phases after a stop failure. It also uses
a container-removal barrier before network deletion.

## Alternatives rejected

- `docker compose down`: unavailable without a reliable Compose configuration
  and violates the no-runtime-CLI decision.
- Network selection by name prefix: unsafe with custom project/network names.
- Network selection by attachment: could delete external resources.
- Automatic deletion of newly discovered labelled resources: bypasses user
  confirmation.

