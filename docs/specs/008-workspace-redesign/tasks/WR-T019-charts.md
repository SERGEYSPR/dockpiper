---
id: WR-T019
feature: 008-workspace-redesign
requirements: [WR-FR-010]
acceptance: [WR-AC-010]
depends_on: [WR-T018]
parallel: false
status: done
---

# Render accessible GTK metric cards

[Task index](README.md) · [Requirements](../spec.md) · References [06](<../../../../references/Live container metrics for api-1-6.png>)

## Outcome

Stats shows four labeled time-series cards with current numeric values and an adjustable range.

## Expected changes

Use GTK DrawingArea and Cairo for CPU, memory, network RX/TX and block read/write. Use native labels, consistent time axes, one- and five-minute windows and a single column when narrow. Redraw only affected charts.

**Files or modules**

- `src/app/inspection_view.rs`
- `src/app/style.css`
- `src/app/mod.rs`

## Verification

WR-AC-010 — Feed known rates, gaps, spikes and short histories. Compare labels to samples, change range, resize and stop observation. Verify a real selected running container updates and switching cancels the previous stream.

## Done when

No history is fabricated and keyboard and assistive users can read current values without interpreting color. Record the focused checks and results in [evidence](../evidence.md#wr-t019) or the linked change.
