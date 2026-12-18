# Evidence 006: Volume Management

Recorded: 2026-09-15

## Implemented behavior

- The Volumes page renders only Engine-reported named volumes, sorted by exact
  name, with driver, creation time, scope, attachment summary, loading/error
  states, and search by volume, driver, container, ID, or destination.
- Selecting a named volume inspects it on demand and displays mount point,
  creation time, scope, labels, driver options, driver status, and every known
  running or stopped container destination.
- Container inventory now retains normalized mount type, named-volume identity,
  source, destination, and read-only state. Only mounts whose Engine type is
  exactly `volume` are projected; bind and tmpfs mounts cannot produce volume
  rows or attachments.
- Removal controls require a connected Engine, fresh volume and container
  inventories, and zero attachments. Preparing removal refreshes both
  categories and captures the exact volume name and connection generation.
- Confirmation requires typing the exact case-sensitive name and warns that all
  stored data will be permanently lost. The adapter always sends
  `force=false`; no create, browse, backup, restore, bulk, anonymous-volume, or
  prune operation is exposed.
- Success, conflict, not-found, timeout, cancellation, and reconnection results
  remain explicit. The volume and container inventories refresh after every
  terminal removal response, including Engine-authoritative attachment races.
- Compose project deletion still targets only confirmed containers and
  Compose-labelled networks. Its container-removal adapter sends `v=false`,
  and the real Engine fixture verifies the attached named volume survives.

## Automated evidence

`cargo fmt --check`, `cargo check --all-features`,
`cargo clippy --all-targets --all-features -- -D warnings`, and
`cargo test --all-features` pass. Focused coverage proves:

- stable named-volume sorting and incomplete optional metadata handling;
- running and stopped attachment projection with destination and read-only
  state;
- bind/tmpfs exclusion and no fabrication of missing Engine volumes;
- fresh-inventory and zero-attachment removal eligibility;
- exact, case-sensitive confirmation and connection-generation binding;
- exact-name gateway execution and conflicts never becoming success; and
- list/details search across volume and attachment fields.

## Real Engine fixture

`RUN_DOCKER_VOLUME_REMOVAL_INTEGRATION=1 cargo test --test volume_management -- --nocapture`
passed against the local Docker Engine. The isolated fixture created uniquely
named volumes and scratch-image containers and verified:

- a read-only named-volume attachment to a stopped container projects its
  container and destination and blocks non-forced removal;
- a bind mount does not become a named-volume row;
- an unused volume is removed with the product adapter;
- attaching a container after plan capture produces an authoritative conflict;
  and
- product Compose-project deletion removes its stopped container but preserves
  the attached named volume.

Scoped cleanup removed all `native-docker-desktop-vm-*` fixture containers,
volumes, and images; a post-test Engine inventory found no leftovers.

## Remaining acceptance evidence

Graphical walkthrough evidence remains to be recorded for list and details
metadata, stopped/read-only attachment presentation, disabled removal states,
exact-name confirmation sensitivity, success feedback, and conflict feedback.
Automated UI-model coverage and application startup are not counted as those
manual scenarios.
