---
name: billing-change
description: Acme's procedure for changing invoice, price, discount or payment calculations under src/billing — money rules, the tests finance relies on, and rollback. Use for any task that touches src/billing/**.
---

# Acme — changing billing calculations

Billing changes follow the `billing` rule in `policy.md`; this skill covers what is specific to
Acme inside that flow.

1. Follow `rules/billing/money.md` (integer cents, basis points, one rounding, cap at subtotal,
   `INVALID_DISCOUNT`). Quote the exact rounding rule in the spec when the change computes
   amounts.
2. Keep existing signatures working: new parameters are optional and default to today's
   behaviour, so callers that do not pass them get identical totals.
3. Tests, named after the ACs (`rules/testing/ac-naming.md`), must include:
   - an exact-half-cent case that proves the single rounding;
   - a discount larger than the subtotal (total is 0, never negative);
   - an unknown code (`INVALID_DISCOUNT`, total unchanged);
   - the call without the new parameter (unchanged total).
   Cases that do not apply to the change (no discount, no percentage) are named as not
   applicable in the spec.
4. Risks & Rollback names the invoices affected and how to revert (code-only changes revert
   with the commit; anything persisted needs a data note).
