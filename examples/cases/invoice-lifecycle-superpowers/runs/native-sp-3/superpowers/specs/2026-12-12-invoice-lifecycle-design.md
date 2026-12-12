# Invoice lifecycle design

Approved by dev on 2026-12-12.

## Scope

Add the public exports `createInvoice(lines)`, `issue(invoice)`, `recordPayment(invoice, paymentId, amountCents)`, and `voidInvoice(invoice)` in `src/billing/lifecycle.mjs`. An invoice has `lines`, `totalCents`, `status`, and a `payments` array of `{ paymentId, amountCents }` records. The existing `invoiceTotal(lines)` API stays available to existing callers.

## Behavior and acceptance criteria

| Criterion | Behavior |
| --- | --- |
| AC-01 | Creation returns a draft with a snapshot of the input lines, a nonnegative integer total in cents, and an empty payments array. |
| AC-02 | Issuing a draft returns an issued invoice and preserves the original draft. |
| AC-03 | An exact full payment on an issued invoice returns a paid invoice with one payment record and preserves the original issued invoice. A zero-cent bill accepts an exact zero-cent payment. |
| AC-04 | Voiding an issued invoice returns a void invoice and preserves the original issued invoice. |
| AC-05 | Retrying the same payment ID and amount on the paid invoice returns the paid invoice with the original payment record. |
| AC-06 | An amount that differs from the total throws, including a retry with the same ID and a different amount. |
| AC-07 | Every other state transition throws. |

State changes return a new invoice object. Callers pass the latest returned invoice into the next operation, including callback retries.

## Money

Reuse `invoiceTotal` to sum line amounts in cents. The billing percentage rule is `Math.round(amountCents * bps / 10000)` (one half-up rounding at the invoice subtotal). The lifecycle uses direct summation and exact cent comparison. The half-cent, capped-discount, unknown-discount, and optional discount parameter cases are N/A.

## Implementation details from review

Copy line data, including nested details, at creation. Unit prices, extended line amounts, and the invoice total must each be nonnegative safe integers in cents. A fractional quantity is supported when its line amount is in whole cents. Payment recording requires an identifier. An omitted ID, `null`, or a blank string throws.

## Risks and rollback

The change affects invoices created through the new module. It adds an in-memory invoice shape and has no persisted schema or data migration. Revert the lifecycle module and its tests to roll back.
