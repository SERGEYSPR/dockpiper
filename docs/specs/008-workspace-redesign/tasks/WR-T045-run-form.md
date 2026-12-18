---
id: WR-T045
feature: 008-workspace-redesign
requirements: [WX-FR-045]
acceptance: [WX-AC-045]
depends_on: [WR-T044]
parallel: false
status: done
---

# Build the Run container form

[Task index](extensions.md) · [Requirements](../extensions.md) · References [01](<../../../../references/Dockyard Container Management Dashboard-1.png>), [04](<../../../../references/Images workspace with open action menu-4.png>), [09](<../../../../references/Dockyard run container form-9.png>)

Approved for this release under the [extension contract](../contracts/extensions.md).

## Outcome

A local image selection opens a prefilled, editable form that preserves valid inputs across tabs.

## Expected changes

Implement identity fields, repeatable port and mount rows, environment, network, advanced options, inline validation and preview. Keep entry points hidden until submission exists.

**Files or modules**

- `src/app/mod.rs`
- `src/app/run_view.rs`
- `src/app/image_view.rs`

## Verification

WX-AC-045 — Exercise add and remove rows, tab switches, keyboard navigation, validation, cancel and a missing image. Confirm editing makes no mutation.

## Done when

The form produces the validated draft and can be canceled without side effects. Record the focused checks and results in [evidence](../evidence.md#wr-t045) or the linked change.
