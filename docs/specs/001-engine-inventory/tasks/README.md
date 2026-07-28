# Tasks 001: Engine Inventory

| Order | Task | Depends on | Parallel |
| --- | --- | --- | --- |
| 1 | [EI-T001 Project scaffold](EI-T001-project-scaffold.md) | — | No |
| 2 | [EI-T002 Domain and gateway contracts](EI-T002-domain-gateway-contracts.md) | EI-T001 | No |
| 3 | [EI-T003 Endpoint and connection](EI-T003-endpoint-connection.md) | EI-T002 | No |
| 4 | [EI-T004 Initial inventory](EI-T004-initial-inventory.md) | EI-T003 | No |
| 5 | [EI-T005 Events and reconnection](EI-T005-events-reconnection.md) | EI-T004 | No |
| 6 | [EI-T006 Shell states and refresh](EI-T006-shell-states.md) | EI-T004 | Yes, with EI-T005 |
| 7 | [EI-T007 Feature acceptance](EI-T007-feature-acceptance.md) | EI-T005, EI-T006 | No |

Feature 001 is complete only after EI-T007 records evidence for EI-AC-001
through EI-AC-008.

