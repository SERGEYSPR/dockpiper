# Feature Specification 005: Image Management

Status: Implemented; graphical acceptance evidence in progress
Roadmap: [R5](../../product/roadmap.md)  
Product requirements: PR-008, PR-011

## Intent

List and inspect local Docker images and allow deliberate, non-forced removal
without registry, build, tagging, or prune capabilities.

## User stories

- `IM-US-001` (P1): As a user, I can understand local image identity, tags,
  size, age, and container usage.
- `IM-US-002` (P1): As a user, I can remove an eligible image after reviewing
  its exact identity and consequences.

## Functional requirements

- `IM-FR-001`: The system shall list image IDs, repository tags, digests,
  created time, size, and dangling status.
- `IM-FR-002`: The system shall inspect architecture, OS, labels, and exposed
  ports on demand.
- `IM-FR-003`: The system shall derive referencing containers from the complete
  running and stopped container inventory.
- `IM-FR-004`: Image identity shall remain distinct from mutable tags.
- `IM-FR-005`: Removal shall always require confirmation showing the selected
  tag or ID and known container references.
- `IM-FR-006`: Removal shall be non-forced.
- `IM-FR-007`: Known container usage shall disable normal removal, while Engine
  conflict responses remain authoritative.
- `IM-FR-008`: Multi-record untag/delete responses shall be represented without
  falsely claiming all content disappeared.
- `IM-FR-009`: Images and affected usage shall refresh after removal.

## Acceptance scenarios

- `IM-AC-001`: An image with multiple tags appears once by image identity and
  lists all tags.
- `IM-AC-002`: A dangling image displays clearly without a fabricated tag.
- `IM-AC-003`: A stopped container counts as an image reference.
- `IM-AC-004`: Confirmed eligible removal uses non-forced deletion and reflects
  returned untag/delete records.
- `IM-AC-005`: A daemon conflict leaves the image visible and explains the
  blocking reference.

## Exclusions from this slice

- Pull, build, push, tag, registry search/login, bulk deletion, and prune.
- Force removal.
- Creating a container from an image.

## Release integration

WX-FR-041–048 own registry interactions, tags, creation and builds. See the [extension requirements](../008-workspace-redesign/extensions.md).
