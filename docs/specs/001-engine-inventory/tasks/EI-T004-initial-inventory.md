---
id: EI-T004
feature: 001-engine-inventory
requirements: [EI-FR-006, EI-FR-007, EI-FR-008, EI-FR-011]
acceptance: [EI-AC-002, EI-AC-007]
depends_on: [EI-T003]
parallel: false
status: done
---

# Implement the initial authoritative inventory

## Outcome

Connection produces a generation-tagged snapshot containing all containers,
images, volumes, and networks with independent category freshness.

## Expected changes

- Implement Bollard list adapters and normalized conversions.
- Request containers with stopped containers included.
- Load categories concurrently and publish atomically.
- Preserve prior successful values on partial refresh failure.

## Verification

- Conversion fixtures with missing fields and unknown states.
- Integration fixture with running and stopped containers.
- Partial category failure test using a mock gateway.

## Done when

EI-AC-002 and EI-AC-007 pass and every snapshot invariant is enforced.

## Evidence

- Container listing uses Engine `all=true`; categories load concurrently and
  publish together, retaining prior values if an individual category fails.
- Mock coverage proves a volume failure leaves the container category fresh.
- `RUN_DOCKER_INTEGRATION=1 cargo test --no-default-features --test engine_inventory`
  passed against the local Engine without mutation.
