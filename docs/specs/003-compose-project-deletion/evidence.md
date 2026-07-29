# Evidence 003: Compose Project Deletion

## Implemented behavior

- `src/domain/project_deletion.rs` builds immutable plans from fresh exact-label
  container and network inventory. Attachment-only, unlabelled, external, and
  similarly named networks cannot become deletion targets.
- `src/sync.rs` executes one phase at a time: refresh, graceful stop,
  membership revalidation, non-forced container removal, authoritative absence
  verification, then exact-ID Compose-network removal.
- The executor never represents volumes or images as targets. Container
  removal uses `force=false` and `v=false`; network removal has no force or
  prune path.
- `src/app/mod.rs` provides `Delete project`, an exact target confirmation,
  preserved-resource explanation, phase-aware results, and retry restricted to
  previously confirmed failed network IDs.

## Automated verification — 2026-07-29

Passed:

```text
cargo fmt
cargo check --features ui
cargo clippy --all-targets -- -D warnings
cargo test
```

The test suite contains unit-level evidence for:

- exact ownership selection and immutable plan generation;
- stop-before-remove ordering and preservation of an unlabelled attached
  external network;
- stop-failure barrier preventing all container and network deletion;
- new project-member drift aborting before container removal; and
- exact failed-network retry after a conflict.

## Remaining acceptance evidence

A real Compose fixture against the Engine selected by the application remains
pending. It must prove the full before/after resource IDs for running and
stopped service containers, Compose networks, a named volume, an image, and an
unlabelled external network. No fixture was created during implementation, so
this evidence does not mutate the user's Docker Engine.
