# Product Glossary

## Container

An existing Docker container in any Engine state, including created, running,
paused, restarting, removing, exited, or dead.

## Workload

A container or an exact Compose project. Grouped mode includes a separate
Standalone section for unlabelled containers. The section has no project
identity or group operations. Flat mode lists only containers.

## Standalone container

A container with no non-empty `com.docker.compose.project` label.

## Compose project

The runtime group identified by the exact value of
`com.docker.compose.project`. The application derives it from Engine resources;
it does not require a Compose file.

## Compose service

The service name from `com.docker.compose.service`. A missing service label does
not remove the container from its project.

## Project network

A Docker network whose exact, non-empty `com.docker.compose.project` label
matches the project being inspected or deleted.

## External network

A network not created as a project-owned Compose resource. Attachment to a
project container alone does not make a network eligible for project deletion.

## Project deletion

A confirmed, down-equivalent sequence that gracefully stops project
containers, removes those containers, and then removes confirmed project
networks. It preserves volumes and images.

## Inventory snapshot

An application-owned, normalized view of containers, images, volumes, and
networks from one Engine connection generation.

## Authoritative refresh

A new Engine query used to establish actual state after events or mutations.
Optimistic UI state never replaces this refresh.

## Partial result

An operation where some targets succeeded, failed, were skipped, or disappeared.
It must not be displayed as complete success.

## Rootful Engine

A Docker daemon whose control commonly grants root-equivalent host capability.

## Rootless Engine

A Docker daemon running within a non-root user context, typically exposing its
socket below the user's runtime directory.
