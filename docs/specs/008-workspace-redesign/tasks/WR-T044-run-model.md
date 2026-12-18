---
id: WR-T044
feature: 008-workspace-redesign
requirements: [WX-FR-044]
acceptance: [WX-AC-044]
depends_on: [WR-T012]
parallel: false
status: done
---

# Define the Run container draft and validation

[Task index](extensions.md) · [Requirements](../extensions.md) · References [09](<../../../../references/Dockyard run container form-9.png>)

Approved for this release under the [extension contract](../contracts/extensions.md).

## Outcome

A typed draft represents an exact local image, name and validated runtime configuration.

## Expected changes

Define host IP, port, protocol, mounts, environment, network and advanced options. Specify a redacted human-readable preview and separate create and start outcomes.

**Files or modules**

- `src/domain/`
- `src/docker/gateway.rs`
- `tests/`

## Verification

WX-AC-044 — Cover duplicate bindings, IPv6, invalid paths, reserved names, missing image, secret values and unsupported options with pure tests.

## Done when

Invalid drafts cannot be submitted and preview output never exposes secret values. Record the focused checks and results in [evidence](../evidence.md#wr-t044) or the linked change.
