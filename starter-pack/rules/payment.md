---
id: payment
title: Payment rules
invariants:
  - All monetary amounts, prices and totals are non-negative safe integers in minor units (cents); never use floating point.
  - Provider callbacks are idempotent: duplicate delivery of the same provider transaction id books money once and returns the same outcome.
  - Every money movement writes an audit record with provider id, amount and outcome.
  - Tests cover duplicate delivery, out-of-order delivery and amount mismatches.
---

# Payment rules

Applies to code that books, refunds or settles money.

- Amounts are integers in minor units (cents). No floating point.
- Provider callbacks are idempotent: the same callback (same provider transaction id) delivered
  twice books money once and returns the same response.
- Every money movement writes an audit record with the provider id, amount and outcome.
- Tests cover duplicate delivery, out-of-order delivery and amount mismatches.
