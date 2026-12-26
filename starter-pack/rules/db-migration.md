---
id: db-migration
title: Database Migration Safety Rules
severity: mandatory
applies_to: [coding, review]
invariants:
  - Never modify or rewrite an already-published migration file; always add a monotonic forward migration.
  - Keep schema changes expand-and-contract compatible so running services do not break during rollout.
  - Protect multi-tenant tables with Row-Level Security (RLS) policies and include an explicit rollback plan.
---

# Database Migration Safety Rules

Applies to SQL migrations, database schema definitions, and persistence layers.

- Add nullable columns or defaults before backfilling and tightening constraints.
- Avoid long-running table locks on hot tables without explicit maintenance notes.
- Every new tenant-scoped table must include tenant isolation policies and migration tests.
