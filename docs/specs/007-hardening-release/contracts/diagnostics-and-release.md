# Contract 007: Diagnostics and Release

## Diagnostic projection

Input is limited to approved application metadata, normalized error summaries,
inventory counts/freshness, connection versions, and project deletion results.
No arbitrary JSON or debug object may be appended.

Output is a human-readable UTF-8 report suitable for local save/copy. Remote
upload is absent.

## Package contract

Each package:

- installs one application binary;
- installs desktop metadata and icons under distribution conventions;
- declares GTK/libadwaita runtime dependencies;
- installs settings schema when selected;
- does not depend on Docker CLI, Compose CLI, Docker Desktop, or a VM;
- leaves system Docker configuration unchanged.

## Test cleanup contract

Every integration run generates a unique fixture label. Cleanup:

1. lists candidates by that exact label;
2. validates IDs and expected resource types;
3. removes only validated fixture targets;
4. records leftovers;
5. never calls prune.

