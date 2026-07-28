---
id: IM-T001
feature: 005-image-management
requirements: [IM-FR-001, IM-FR-002, IM-FR-004]
acceptance: [IM-AC-001, IM-AC-002]
depends_on: [EI-T007]
parallel: false
status: planned
---

# Implement image identity, list, and details

## Outcome

Images render once by full ID with all tags/digests, dangling state, metadata,
stable sorting, and on-demand details.

## Expected changes

- Implement image view projection and inspect gateway extension.
- Build list, search, loading/error, and details components.
- Handle multi-tag, untagged, and missing optional metadata.

## Verification

Model and component fixtures for multi-tag, dangling, duplicate references, and
inspect failure.

## Done when

IM-AC-001 and IM-AC-002 pass.

