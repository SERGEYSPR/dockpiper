---
id: HR-T004
feature: 007-hardening-release
requirements: [HR-FR-005, HR-FR-006, HR-FR-007, HR-FR-009, HR-NFR-004]
acceptance: [HR-AC-004]
depends_on: [HR-T001]
parallel: true
status: planned
---

# Produce Debian and RPM packages and installation documentation

## Outcome

Debian and RPM artifacts install a desktop-integrated application with required
libraries and documentation, without installing or reconfiguring Docker.

## Expected changes

- Add package manifests, desktop entry, icons, metadata, settings schema, and
  license notices.
- Document supported distributions and rootful/rootless permission diagnosis.
- Test clean install, upgrade, launch, and uninstall.
- Confirm no Docker/Compose/Desktop/VM dependency or host mutation.

## Verification

Package lint plus install/upgrade/uninstall smoke tests on target distributions.

## Done when

HR-AC-004 passes for both package formats.

