---
name: payment-review
description: Review a change to payment, billing or refund code against the team's payment rules (idempotency, integer money, audit). Use before verifying any task that touches money movement.
---

# Payment review

1. Read `rules/payment.md` from the same engineering assets.
2. List every entry point the change touches that books or moves money.
3. For each: is a duplicate delivery booked once? Are amounts integer minor units? Is an audit
   record written on success and failure?
4. Check that tests exist for duplicate delivery and amount mismatch, and that they fail without
   the change.
5. Write findings as a short list (location, problem, fix). Record the outcome as a manual or
   agent verification (`check_id: payment-review`) — not as an approval.
