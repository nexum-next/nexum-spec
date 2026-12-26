---
id: tech-spec.standard
artifact: tech-spec.md
kind: coding
phase: design
strictness_rank: 1
required_sections:
  - Goals & Non-Goals
  - Architecture & Contracts
  - Write-Set
  - Acceptance Mapping
  - Risks & Rollback
extract_paths_from: Write-Set
---

# Technical Specification: {{task.title}}

## Goals & Non-Goals
- **Goals**: Describe the exact user-visible or system behavior being delivered.
- **Non-Goals**: Explicitly list out-of-scope changes to prevent scope creep.

## Architecture & Contracts
- Summarize module boundaries, data flow, and API / schema contracts.
- Note backwards-compatibility guarantees.

## Write-Set
- `path/to/file`: Summary of intended change.

## Acceptance Mapping
- `AC-1`: Covered by `<test or verification method>`.

## Risks & Rollback
- Key failure modes and safe rollback steps.
