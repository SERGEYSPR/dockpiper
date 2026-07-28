# Implementation Plan 007: Hardening and Release

## Summary

Unify error presentation and diagnostic projection, complete accessibility and
long-run validation, produce Debian/RPM packages, execute the support matrix,
and perform final specification convergence.

## Constitution check

- No new capability: pass.
- No elevated GUI or automatic permission mutation: required in docs/tests.
- Diagnostic privacy: allow-list projection.
- Test isolation: exact labelled resources and no prune.
- Traceability: final convergence matrix.

## Source and artifact boundaries

```text
src/domain/diagnostics.rs
src/features/diagnostics/
packaging/deb/
packaging/rpm/
data/icons/
data/resources/
data/schemas/
tests/docker/
tests/gui/
docs/release/
```

## Error presentation

- row inline error for object failures;
- result panel for batch/deletion phases;
- feature banner for stale category;
- application connection page for endpoint failures;
- toast only for concise transient confirmations.

## Packaging

Build packages from the same locked source state. Install binary, desktop entry,
icons, metadata, and settings schema. Test clean install, upgrade, launch, and
uninstall on supported distribution containers/VM test environments; the
product itself still introduces no VM.

## Release verification

- Automated unit/adapter/integration/GUI checks.
- Manual Wayland/X11, GNOME/KDE, rootful/rootless matrix.
- Long-running events, logs, stats, reconnect, and shutdown.
- Representative large inventory timing/memory report.
- Traceability matrix and spec/code convergence review.

