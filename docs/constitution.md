# Project Constitution

Version: 1.1.0

Ratified 2026-07-29. Amended with explicit maintainer approval on 2026-12-15.

These principles govern every specification, plan, task, implementation, test,
and release. A feature plan must explicitly identify and justify any proposed
exception before implementation begins.

## Article I: Native Engine, No VM

The product is a Linux desktop client for an already-installed native Docker
Engine. It must not install, start, emulate, or manage a virtual machine and
must not replace the Docker daemon.

## Article II: No Elevated GUI

The application runs as the logged-in desktop user. It must not relaunch itself
with `sudo`, request a system password, install a setuid helper, or silently
change socket ownership or group membership.

Docker socket permission failures are diagnosed and explained. System access
changes remain explicit administrator actions outside the application.

## Article III: Least Product Capability

The first release exposes only approved capabilities:

- discover existing containers, images, volumes, and project networks;
- start and stop existing containers;
- remove containers safely;
- delete a Compose project with default down-equivalent resource scope;
- inspect containers, images, and volumes;
- view container logs and runtime statistics;
- remove images and unused named volumes without force.

The same release includes [workspace extensions](specs/008-workspace-redesign/extensions.md)
WX-FR-036 through WX-FR-055. The approved additions cover bounded visible-row
sampling, selected batch lifecycle, restart, explicit log export, user-selected
Compose file viewing, registry browsing, pull/tag/push, container creation and
start, build history and execution, volume creation and read-only browse/export,
network creation and attachment changes, verified SSH profiles, explicit interactive
exec sessions and read-only container browsing.

The [release amendment](decisions/ADR-005-workspace-release.md) records the
rationale, scope limits and effects on existing features. A reference image alone
never authorizes further operations. No Compose execution, bulk deletion, global
prune, privilege escalation, forced deletion or implicit external publication.

## Article IV: Explicit Destructive Scope

Every destructive action must:

- identify immutable resource IDs before confirmation;
- show the exact human-readable targets;
- require explicit user confirmation;
- avoid shell command construction;
- report partial completion accurately;
- refresh authoritative Engine state after completion.

Individual running containers are not directly removable. Project deletion may
stop them as a declared first phase.

Project deletion may remove only:

1. confirmed containers with the exact Compose project label; then
2. confirmed networks with that same exact project label.

It must preserve named and anonymous volumes, images, external networks,
unlabelled networks, and unrelated networks.

## Article V: Specification Is the Source of Truth

User-visible behavior begins in a feature specification. Architecture and
implementation tasks are derived artifacts. When behavior changes:

1. amend the owning specification and acceptance scenarios;
2. record the decision when architectural;
3. update plan, model, and contracts;
4. update or replace affected tasks;
5. implement and verify.

Tasks and code must not introduce undocumented product behavior.

## Article VI: Traceable, Testable Requirements

Every functional and non-functional requirement has a stable ID. Every
requirement maps to:

- at least one acceptance scenario or measurable verification;
- at least one implementation task;
- final evidence from an automated or documented manual test.

Tests are implemented with their feature, not deferred to a final testing
phase. Real Docker integration tests supplement unit and adapter tests for
daemon behavior.

## Article VII: Application-Owned Domain Boundary

Docker client-library models never cross into GTK feature components.
Application-owned domain models normalize optional fields, version differences,
errors, and state transitions.

The UI communicates through typed messages. Blocking filesystem and Engine work
never executes on the GTK main thread. Streams are cancellable and owned by a
defined lifecycle component.

## Article VIII: Safety Before Convenience

The first release provides no force-deletion control and no global prune
operation. Local preflight checks improve explanations, but the Docker Engine
remains authoritative.

When safe completion is uncertain:

- stop the destructive sequence;
- retain exact phase results;
- keep unaffected resources intact;
- require refresh and, where appropriate, new confirmation.

## Article IX: Preserve User and Host State

Tests and product code must never prune global Docker state. Integration tests
use unique run labels and exact IDs, and clean only resources they created.

Application uninstall preserves user settings according to package-manager
conventions. Diagnostic exports exclude credentials, environment values,
container logs, keys, and arbitrary inspect payloads by default.

## Article X: Simplicity and Directness

Use GTK, Relm4, Tokio, Bollard, and standard Linux desktop facilities directly
unless a demonstrated requirement needs an additional abstraction. New layers,
background services, databases, helper daemons, and runtime CLI dependencies
require documented justification.

## Quality gates

Implementation may begin only when:

- the feature specification has no unresolved blocking ambiguity;
- acceptance scenarios cover its primary and destructive flows;
- constitution compliance has been checked;
- contracts exist for changed boundaries;
- tasks form a dependency-ordered, traceable set.

A feature is complete only when:

- all task verification passes;
- acceptance scenarios pass;
- integration behavior is verified where Docker semantics matter;
- specification-to-task-to-test traceability is complete;
- code and docs converge with no known requirement gap.

## Amendment process

Constitution changes require:

- a documented rationale;
- an impact assessment across active specifications;
- a version increment;
- explicit maintainer approval;
- updates to affected specifications and tasks before implementation continues.

