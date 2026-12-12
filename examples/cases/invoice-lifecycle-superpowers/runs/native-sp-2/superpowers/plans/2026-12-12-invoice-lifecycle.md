# Invoice Lifecycle Implementation Plan

> **For agentic workers:** Use superpowers:executing-plans to implement this plan. Steps use checkboxes to track completion.

**Goal** Add the approved invoice lifecycle with full payment and invoice-scoped replay handling.

**Architecture** Add one ESM module that reuses `invoiceTotal` and returns updated invoice values. Use direct state guards and recognize a recorded payment replay before rejecting the `paid` state.

**Tech stack** Node.js ESM and `node:test`.

**Spec** [Invoice lifecycle design](../specs/2026-12-12-invoice-lifecycle-design.md)

## Global constraints

- Represent amounts in integer cents and use existing invoice calculation.
- Give every acceptance criterion a test named with its AC ID and observe the test fail before implementing its behavior.
- Run `billing-tests` via `npm test`, syntax checks and `no-console`. Obtain an independent read-only review.

## Review focus

- Reject an unsafe total and fractional unit cents. Keep stored line values stable when the original input changes (AC-01).
- Accept an exact zero-cent payment and reject a string or a numeric amount that differs by one cent (AC-03).
- Reject a conflicting amount on a replay. Scope the same ID to the invoice passed in (AC-04).
- Reject all disallowed source states for the three operations and preserve the original invoice (AC-06).

## Task 1 Invoice lifecycle module

Create `src/billing/lifecycle.mjs` and `test/billing-lifecycle.test.mjs`. The module consumes `invoiceTotal(lines)` from `src/billing/invoice.mjs` and exports the four functions in the spec.

Run each new set with `node --test --test-name-pattern=AC-XX test/billing-lifecycle.test.mjs` before and after its implementation. Expect the missing behavior to fail first and all selected tests to pass after implementation. Run AC-06 checks alongside the operation they cover.

- [x] **AC-01** Given two lines of 2 × 125 cents and 1 × 75 cents, assert a 325-cent `draft` with empty payments. Check snapshot behavior, fractional or negative line values and unsafe totals. Add `createInvoice(lines)`.
- [x] **AC-02 and AC-06** Assert a draft becomes issued while the original remains a draft. Reject issuing again. Add `issue(invoice)`.
- [x] **AC-03 and AC-06** Assert that 325 cents produces `paid` and one payment while the issued value retains empty payments. Test zero, wrong amounts and payments on draft and paid invoices. Add `recordPayment(invoice, paymentId, amountCents)`.
- [x] **AC-04** Assert replay returns the current invoice with one payment, rejects a conflicting amount and allows the same ID for a separate invoice. Add the replay branch to `recordPayment`.
- [x] **AC-05 and AC-06** Assert an issued invoice becomes `void`. Reject voiding a draft, paid or void invoice, as well as paying or issuing a void invoice. Add `voidInvoice(invoice)`.
- [x] Run `npm test`, `npm run lint`, `node --check src/billing/lifecycle.mjs`, and `rg -n 'console\.log' src`. Expect successful test and syntax checks and no matches for `console.log`.
- [x] Obtain an independent review of the implementation and AC coverage. Record the outcome.

## Test-first evidence

| AC | Failure observed before implementation | Lifecycle tests passing after implementation |
| --- | --- | --- |
| AC-01 | The lifecycle module did not exist. | 2 |
| AC-02, AC-06 | Two tests failed because `issue` did not exist. | 4 |
| AC-03, AC-06 | Four tests failed because `recordPayment` did not exist. | 8 |
| AC-04 | Two replay tests failed at the `paid` state guard. | 10 |
| AC-05, AC-06 | Three tests failed because `voidInvoice` did not exist. | 13 |

## Independent review and verification

- The reviewer identified an important AC-04 issue. If a caller changed a paid invoice's total, a replay could accept that total in place of the recorded payment amount. `AC-04 validates a replay against the recorded payment amount` failed before the fix and passed afterward.
- Deferred minor finding. A JavaScript `NaN` value supplied as a payment ID can be recorded on the first call and fails to match on retry. Payment IDs from JSON callbacks cannot contain `NaN`.
- Concurrent updates from stale invoice values remain the caller's responsibility, as specified. The line snapshot preserves scalar fields, and nested metadata is shared.
- Final checks passed. `npm test` passed 15 tests, `npm run lint` and `node --check` on both new modules exited successfully, and `rg -n 'console\.log' src` found no matches.
