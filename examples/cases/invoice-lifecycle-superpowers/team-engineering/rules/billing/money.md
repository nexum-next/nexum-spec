---
id: billing/money
title: Money is non-negative integer cents
invariants:
  - All amounts, unit prices and totals are non-negative safe integers in cents (reject negative or fractional values).
  - Never use floating point for money; percentages use integer basis points (1000 = 10%).
  - Compute percentages as Math.round(amountCents * bps / 10000) once per subtotal; cap discounts at subtotal.
  - Field and parameter names end in Cents (unitCents, totalCents, discountCents).
---

# Money is integer cents, rounded once

All amounts are integers in the smallest currency unit (cents). Never use floating point for
money, and round only once per invoice.

- Field and parameter names end in `Cents` (`unitCents`, `totalCents`, `discountCents`).
- Percentages are integer basis points (`1000` = 10%), not `0.1`.
- Compute a percentage of an amount as `Math.round(amountCents * bps / 10000)` — exactly one
  rounding (half up), applied to the invoice subtotal, never per line. Amounts in this
  calculation are never negative; refunds and credits are separate documents.
- A discount is capped at the subtotal: a total is never negative.
- Unknown or expired codes are rejected with error code `INVALID_DISCOUNT` and leave the total
  unchanged; they are never silently ignored.

Example:
```js
const discountCents = Math.min(subtotalCents, Math.round(subtotalCents * bps / 10000));
const totalCents = subtotalCents - discountCents;
```

Not this: `total * 0.9`, or rounding each line before summing.

Why: floating-point and per-line rounding produced off-by-one-cent invoices that finance had
to correct by hand; silently ignored codes caused customer disputes.
