---
id: api-contract
title: API & Schema Compatibility Rules
severity: mandatory
applies_to: [coding, review]
invariants:
  - Keep public API and wire protocol changes backwards-compatible; additions must be optional unless versioned.
  - Validate and sanitize all untrusted request payloads at the boundary with explicit error codes.
  - Keep client and server schema definitions synchronized in a single contract source.
---

# API & Schema Compatibility Rules

Applies to HTTP/RPC handlers, shared schema packages, and persisted JSON/YAML contracts.

- Breaking field renames, removals, or semantic changes require an explicit version bump.
- Boundary handlers must reject malformed payloads, oversized inputs, and unknown enum values deterministically.
- Update contract tests whenever request or response fields change.
