# Specification-Driven Development Process

## Purpose

This process keeps product intent, design, implementation, and verification
traceable. Each roadmap slice passes through its own specification cycle and
leaves a demonstrable product increment.

## Artifact lifecycle

```text
Constitution
    ↓
Product specification and roadmap
    ↓
Feature specification
    ↓ clarify
Research and architecture decisions
    ↓
Plan, data model, and contracts
    ↓ checklist and cross-artifact analysis
Traceable tasks
    ↓
Tests and implementation
    ↓
Acceptance and convergence
```

### 1. Specify

Create or amend a feature `spec.md`. Describe:

- user intent and value;
- prioritized user stories;
- functional requirements;
- non-functional requirements;
- acceptance scenarios;
- edge cases;
- explicit exclusions.

Do not choose libraries, modules, or source files in the specification.

### 2. Clarify

Resolve behavior that would materially change the result. Record the answer in
the specification instead of leaving it only in chat or a task.

Examples:

- Does project deletion stop running containers?
- Which networks are eligible for deletion?
- Are named volumes preserved?
- What happens after partial failure?

No blocking `NEEDS CLARIFICATION` marker may remain before planning.

### 3. Research and decide

Use `research.md` for external behavior, compatibility, and alternatives.
Architecturally durable decisions belong in an ADR. Research records evidence;
an ADR records the selected decision and its consequences.

### 4. Plan

Create `plan.md`, `data-model.md`, and contracts. The plan owns:

- technical context and dependencies;
- source boundaries;
- concurrency and lifecycle behavior;
- error and recovery strategy;
- security implications;
- test strategy;
- constitution compliance.

### 5. Check specification quality

Complete `checklist.md` before generating or approving tasks. A checklist tests
the requirements, not the code:

- Is every requirement unambiguous?
- Can success be observed?
- Are destructive targets and preserved resources explicit?
- Are disconnected and partial states covered?
- Is scope free of accidental implementation detail?

### 6. Decompose into tasks

Tasks are ordered by:

1. setup required only by this feature;
2. blocking contracts and models;
3. one complete user-story path at a time;
4. cross-story polish and acceptance.

Tests belong in the task that introduces behavior or immediately precede its
implementation task. A final release task may aggregate tests but must not be
the first place a feature is verified.

### 7. Analyze traceability

Before implementation, verify:

- every requirement ID appears in at least one task;
- every acceptance scenario appears in a verification section;
- no task introduces behavior missing from the specification;
- plan and contracts do not contradict the specification;
- dependencies form an acyclic graph;
- parallel tasks do not modify the same contract or state owner.

### 8. Implement

Work in dependency order. Prefer one feature branch or worktree per roadmap
slice and one coherent commit per task. Do not mix unrelated roadmap features.

For behavior tasks:

1. add or identify the failing verification;
2. confirm the failure represents the requirement;
3. implement the smallest compliant behavior;
4. run focused checks;
5. run affected feature checks;
6. update task status and evidence.

### 9. Accept and converge

Run all acceptance scenarios, including real Docker integration where the
Engine is authoritative. Compare specification, plan, contracts, tasks, code,
and tests.

If a gap exists:

- requirement problem: fix `spec.md`;
- architecture problem: fix the plan, contract, or ADR;
- missing work: append or amend a task;
- code defect: fix implementation and tests.

Repeat until no known gap remains, then update the roadmap entry.

## Task file contract

Each task uses this metadata:

```yaml
---
id: WM-T003
feature: 002-workload-management
requirements: [WM-FR-001, WM-FR-002]
acceptance: [WM-AC-001]
depends_on: [WM-T002]
parallel: false
status: planned
---
```

Allowed states:

- `planned`: valid but not dependency-ready;
- `ready`: dependencies and quality gates pass;
- `in-progress`: actively being implemented;
- `blocked`: cannot proceed without an identified external change;
- `done`: verification and acceptance evidence are recorded.

Each task must contain:

- one measurable outcome;
- bounded implementation work;
- expected files or modules when known;
- focused verification;
- explicit done conditions.

Task IDs and requirement IDs are immutable after another artifact references
them. Superseded items are marked as such rather than renumbered.

## Definition of ready

A task is ready when:

- referenced requirements and acceptance scenarios exist;
- dependencies are done;
- required contracts are approved;
- destructive scope is explicit;
- verification can be executed;
- there is no unresolved design choice hidden in the task.

## Definition of done

A task is done when:

- its implementation is complete;
- focused formatting, linting, and tests pass;
- referenced acceptance behavior passes as far as the task can demonstrate;
- errors and partial outcomes are covered;
- no unrelated behavior was added;
- evidence is recorded in the task or linked change.

## Change control

Change the earliest authoritative artifact that owns the decision.

For example, changing project deletion to remove Compose-created networks
requires:

1. product and feature requirement updates;
2. acceptance scenarios proving preserved and removed resources;
3. an ADR or ADR amendment for deletion semantics;
4. plan, model, and contract updates;
5. new or amended tasks;
6. integration evidence.

Do not patch only the implementation task.

## Parallel work

A task may set `parallel: true` only when:

- all shared contracts it consumes are stable;
- it does not edit the same state owner as another parallel task;
- its test fixtures use isolated identifiers;
- merging it cannot change another task's acceptance semantics.

## Recommended review checkpoints

- Specification review: product behavior and edge cases.
- Plan review: architecture, contracts, security, and constitution compliance.
- Task review: traceability, size, ordering, and parallel safety.
- Feature review: acceptance evidence and convergence.
- Release review: package matrix, diagnostics, performance, and documentation.

