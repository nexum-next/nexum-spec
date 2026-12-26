---
name: schema-migration-review
description: Verify SQL migrations for expand-and-contract safety, lock impact, RLS isolation, and rollback readiness.
kinds: [coding, review]
load_mode: on-demand
---

# Schema Migration Review

When a change touches database migrations or schema queries, check every item before handover:

1. **Monotonicity**: New SQL files strictly append; existing migrations are untouched.
2. **Zero-downtime rollout**: New columns have defaults or allow NULL; destructive drops happen in a separate release.
3. **Tenant isolation**: Tenant-scoped tables enable RLS and define explicit policies.
4. **Rollback path**: Spec or PR clearly documents how to safely revert code without data loss.
5. **Test coverage**: Integration tests run the migration against a fresh database and verify round-trip reads/writes.
