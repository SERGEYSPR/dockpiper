# Product Traceability

This roll-up maps product requirements to feature specifications. Detailed
feature requirement-to-task mappings are encoded in each task's metadata and
validated before implementation.

## Product requirements

| Product requirement | Owning feature requirements |
| --- | --- |
| PR-001 Existing native Engine, no VM | EI-FR-001–EI-FR-005; constitution Articles I–II |
| PR-002 Running and stopped containers | EI-FR-006; WM-FR-004 |
| PR-003 Compose project grouping | WM-FR-001–WM-FR-006 |
| PR-004 Start/stop existing containers and groups | WM-FR-007, WM-FR-009–WM-FR-011 |
| PR-005 Safe individual container removal | WM-FR-008, WM-FR-011 |
| PR-006 Down-equivalent project deletion | PD-FR-001–PD-FR-016 |
| PR-007 Container inspection/logs/stats | CI-FR-001–CI-FR-012 |
| PR-008 Image management | IM-FR-001–IM-FR-009 |
| PR-009 Volume management | VM-FR-001–VM-FR-008 |
| PR-010 External synchronization | EI-FR-009–EI-FR-014; HR-FR-002 |
| PR-011 Accurate failure reporting | EI-FR-004, WM-FR-010, PD-FR-014–PD-FR-015, IM-FR-007–IM-FR-008, VM-FR-007, HR-FR-001–HR-FR-004 |

## Product acceptance

| Product acceptance | Primary feature evidence |
| --- | --- |
| PA-001 Every container visible exactly once | EI-AC-002; WM-AC-001–WM-AC-003 |
| PA-002 Lifecycle state matches Engine | WM-AC-004–WM-AC-006; PD-AC-001; IM-AC-004; VM-AC-003 |
| PA-003 Project deletion scope | PD-AC-001–PD-AC-003; VM-AC-005 |
| PA-004 Daemon restart recovery | EI-AC-006; HR-AC-002 |
| PA-005 Permission diagnosis without elevation | EI-AC-008; HR-AC-001 |
| PA-006 Debian/RPM desktop installation | HR-AC-004 |

## Current coverage

- Feature specifications: 7
- Feature requirements and constraints: 102
- Feature acceptance scenarios: 46
- Individually traceable task files: 40

Counts are validation aids, not immutable requirements. Stable IDs are the
traceability anchors.

