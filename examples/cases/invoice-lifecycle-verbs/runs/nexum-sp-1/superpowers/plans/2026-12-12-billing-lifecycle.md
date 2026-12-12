# Billing Lifecycle Implementation Plan

> Use `superpowers:executing-plans` to implement this plan. Check off each step as evidence is collected.

**Goal** — Export four functions for creating, issuing, paying, and voiding invoices.

**Architecture** — Reuse `invoiceTotal` at creation. Validate each transition against the input invoice and return its replacement without modifying the input.

**Tech stack** — Node.js ESM, `node:test`, and `node:assert/strict`.

**Spec** — `docs/superpowers/specs/2026-12-12-billing-lifecycle-design.md`

## Global Constraints

- Leave the existing `invoiceTotal(lines)` API intact. Amounts use integer cents.
- The invoice has `lines`, `totalCents`, `status`, and `payments`. A payment has `paymentId` and `amountCents`.
- Use the approved Nexum task in this checkout. Name tests after the ACs and record the first failing test with Nexum. Commits and pull requests stay with the user.

## Review Focus

- Guard against fractional cents hidden by summing two fractional line prices (AC-01).
- Cover a legitimate zero-cent invoice and monetary values outside the safe integer range (AC-01, AC-03).
- Retry against a serialized and restored paid invoice to prove deduplication uses its payment records (AC-04).
- Reject a new payment ID on a paid invoice and any payment on a void invoice (AC-06).
- Exercise state changes with frozen input objects and payment arrays (AC-07).

## Task 1 — Implement and verify the invoice lifecycle

Create `src/billing/lifecycle.mjs` and `test/billing-lifecycle.test.mjs`.

- [x] Write AC-01 tests for `createInvoice(lines)`. For two units at 125 cents and one at 40 cents, expect a `draft` invoice at 290 cents with empty payments. Assert an empty invoice totals zero. Reject two half-cent prices, a fractional total, and a total above `Number.MAX_SAFE_INTEGER`.
- [x] Run `nexum task verify --expect fail --id billing-tests`. Expect the test suite to fail because the new module does not exist. Implement `createInvoice(lines)` using `invoiceTotal` and integer-cent checks, then run `node --test test/billing-lifecycle.test.mjs` and expect AC-01 to pass.
- [x] Add tests for AC-02 through AC-07 before writing the remaining exports. Assert that issuing preserves invoice data, paying records one `{ paymentId: 'payment-1', amountCents: 290 }`, and voiding preserves invoice data. Reject 289, 291, and `'290'`, then accept 290 on the same issued invoice. Accept a zero-cent payment on an issued empty invoice. Replay a saved 290-cent payment after JSON serialization and reject a conflicting amount. Exercise all disallowed transitions and freeze transition inputs to catch mutation.
- [x] Run `node --test test/billing-lifecycle.test.mjs`. Expect AC-01 to pass and the new checks to fail because the remaining functions are absent. Implement `issue(invoice)` for `draft`, `recordPayment(invoice, paymentId, amountCents)` for `issued` with the exact paid replay exception, and `voidInvoice(invoice)` for `issued`.
- [x] Run `npm test`, `npm run lint`, and `node --check src/billing/lifecycle.mjs`. Expect zero failures.
- [x] Add failing AC-01 regressions for intermediate sum overflow and a fractional cent hidden by multiplication. Keep `invoiceTotal` for integer quantities whose absolute sum fits in safe cents. Use exact decimal multiplication and integer summation for fractional quantities or larger signed totals. Add unsafe payment amount and replay identity assertions.

Record the independent review through Nexum and run `nexum task done` to rerun the policy checks and write the delivery record.
