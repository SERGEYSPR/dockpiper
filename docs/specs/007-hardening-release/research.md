# Research 007: Hardening and Release

## Packaging

Native Debian and RPM packages fit the host-socket integration model. Flatpak
is deferred because broad host Docker socket access conflicts with the value of
a sandbox and requires a separately reviewed permission design.

## Desktop integration

GTK/libadwaita packages require a desktop file, icons, application metadata,
and any installed GSettings schema. Package dependencies must match the minimum
GTK/libadwaita versions recorded by feature 001.

## Test isolation

Docker integration fixtures use a unique run label and exact IDs. Cleanup
enumerates and validates those targets and never invokes container, image,
volume, or network prune.

## Diagnostics

Structured tracing provides internal cause chains, while a separate export
projection enforces an allow-list. Allow-listing is safer than attempting to
redact an unrestricted dump.

## Performance

Release thresholds should be based on recorded representative fixtures rather
than invented targets. Required invariants—no main-thread I/O, bounded buffers,
and task cancellation—are specified before numeric measurement.

