# Evidence 005: Image Management

Recorded: 2026-09-15

## Implemented behavior

- The Images page renders one row per full immutable image ID and displays all
  normalized tags and digests. Empty and Docker placeholder tags render as a
  dangling image without inventing `latest`.
- Search covers IDs, tags, digests, and referencing container names and IDs.
  Selecting a row loads architecture, operating system, labels, and exposed
  ports on demand from the local Engine.
- Usage projection prefers authoritative container image IDs and falls back to
  exact known references only when a container image ID is unavailable. The
  complete inventory includes running and stopped containers.
- Removal controls require fresh image and container inventories and no known
  references. Preparing an action refreshes both inventories, validates that
  the exact tag, digest, or ID still belongs to the selected image, and captures
  an immutable confirmation plan.
- The confirmation names the exact reference and full image ID. The Bollard
  adapter always sends `force=false` and `noprune=true`; no force, bulk, prune,
  registry, build, pull, push, or tag operation is exposed.
- Every Engine untag and deleted-content response is retained and displayed.
  Conflicts remain failures, include the Engine's blocking explanation, leave
  the image visible, and trigger the same image/container refresh as success.

## Automated evidence

`cargo fmt --check`, `cargo check --all-features`,
`cargo clippy --all-targets --all-features -- -D warnings`, and
`cargo test --all-features` pass. The suite contains 42 unit tests plus the
inventory and image-management integration targets.

Focused coverage proves:

- duplicate summaries merge by immutable ID while tags remain distinct;
- dangling images have no fabricated tag;
- running and stopped references both disable removal;
- stale inventories and changed exact references reject plan creation;
- inspect conversion preserves platform, labels, and exposed ports;
- search includes identities, references, and usage;
- multi-record untag/delete results remain separate; and
- conflicts cannot be represented as successful removal.

## Real Engine fixture

`RUN_DOCKER_IMAGE_REMOVAL_INTEGRATION=1 cargo test --test image_management -- --nocapture`
passed against the local Docker Engine. The test built a uniquely named scratch
image, inspected its platform and exposed port, created a stopped container,
verified that non-forced removal returned a conflict, removed only that fixture
container, then verified separate untag and deleted-content records. Its scoped
cleanup removed the unique fixture resources.

## Remaining acceptance evidence

Graphical walkthrough evidence remains to be recorded for a representative
multi-tag image, dangling image, details page, confirmation copy, response
banner, and daemon-conflict banner. An isolated graphical startup completed
without GTK/runtime errors, but startup alone is not counted as those manual
scenarios.
