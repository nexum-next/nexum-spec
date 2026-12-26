---
id: tech-spec.high-risk
artifact: tech-spec.md
kind: coding
phase: design
strictness_rank: 2
required_sections:
  - Goals & Non-Goals
  - Architecture & Contracts
  - Write-Set
  - Security, Idempotency & Audit
  - Acceptance Mapping
  - Rollout & Rollback Plan
extract_paths_from: Write-Set
---

# High-Risk Technical Specification: {{task.title}}

## Goals & Non-Goals
- **Goals**: Exact scope and invariants preserved.
- **Non-Goals**: Explicit exclusions.

## Architecture & Contracts
- API, persistence schema, state transitions, and compatibility guarantees.

## Write-Set
- `path/to/file`: Exact planned change.

## Security, Idempotency & Audit
- Authorization / RLS boundaries and input validation.
- Idempotency keys, duplicate-delivery behavior, and audit log fields.

## Acceptance Mapping
- `AC-1`: Verification strategy (unit / integration / e2e) and edge cases.

## Rollout & Rollback Plan
- Phased rollout / feature flag / migration compatibility.
- Step-by-step rollback procedure without data corruption.
