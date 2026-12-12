# Invoice Lifecycle Implementation Plan

> Execute inline with superpowers:executing-plans. Use superpowers:test-driven-development for the acceptance tests and superpowers:requesting-code-review for independent review.

**Goal** Add the approved invoice lifecycle and payment safeguards.

**Architecture** Export functions that return the next invoice snapshot. Reuse `invoiceTotal(lines)` and keep the payment record on the invoice for retries.

**Tech stack** Node.js ESM, `node:test`, and `node:assert/strict`.

**Spec** [Invoice lifecycle design](../specs/2026-12-12-invoice-lifecycle-design.md)

## Global constraints

- Use integer cents and exact amount matching.
- Map each acceptance criterion to one or more `AC-xx` tests.
- Run the project's test suite and `no-console` check, then obtain an independent review.

## Review focus

- Input line edits after creation must leave the saved lines consistent with the calculated total.
- Fractional, negative, and unsafe totals must be rejected.
- A zero-cent total accepts a zero-cent payment.
- Reusing a payment ID with a different amount throws.
- A new payment ID on a paid invoice throws.

## Task 1 — Invoice lifecycle

- [x] Add `test/lifecycle.test.mjs` with the following acceptance checks.

  | Check | Fixture and result |
  | --- | --- |
  | AC-01 | Two units at 275 cents and one at 150 cents produce a 700-cent draft with an empty payment list. Editing the input lines leaves the snapshot intact. Reject fractional, negative, and unsafe totals. |
  | AC-02 | Issuing the draft returns an issued invoice and leaves the draft intact. |
  | AC-03 | Paying the issued invoice 700 cents with `payment-1` adds one payment and returns a paid invoice, with the input invoice intact. Paying a zero-cent invoice zero cents also succeeds. |
  | AC-04 | Voiding the issued invoice returns a void invoice with empty payments and leaves the issued invoice intact. |
  | AC-05 | Applying `payment-1` for 700 cents to the paid invoice returns that invoice with one payment. |
  | AC-06 | Reject 699, 701, 700.5, and the string `'700'` on the issued invoice. Reject the 699-cent retry on the paid invoice. |
  | AC-07 | Reject issuing from issued, paid, and void, voiding from draft, paid, and void, and taking a new payment from draft, paid, and void. |

- [x] Run `node --test test/lifecycle.test.mjs` before implementing. Expect missing-module failure, then use inert exports to confirm each individual acceptance test fails.
- [x] Implement the four lifecycle exports in `src/billing/lifecycle.mjs` with the transitions and integer-cent behavior in the spec.
- [x] Run `npm test`, `npm run lint`, `node --check src/billing/lifecycle.mjs`, and `no-console`. Expect all checks to pass.
- [x] Have an independent reviewer check the implementation and evidence. Record the outcome below.

## Verification record

- Test-first run with `node --test test/lifecycle.test.mjs` reported a missing module. After adding inert exports, the same command reported 0 passed and 10 failed, with assertion failures for AC-01 through AC-07.
- After implementation, `npm test` reported 11 passed and 0 failed, including all 10 lifecycle tests. `npm run lint` and `node --check src/billing/lifecycle.mjs` exited with status 0. `rg -n 'console\.log' src` returned no matches.
- Git metadata is read-only in this workspace. Git refused to create a linked worktree, so the changes are in the supplied checkout.

## Independent review and follow-up

The independent reviewer (`billing_review`) reproduced three issues. Invoice totals could mask invalid line amounts, nested source values could change the stored invoice line, and a payment without an ID could finalize an invoice.

- AC-01 added regressions for invalid unit prices, fractional line amounts, and offsetting negative amounts. `node --test --test-name-pattern='AC-01 rejects' test/lifecycle.test.mjs` showed all three new regressions fail before the fix and all four selected checks pass after it.
- AC-01 and AC-03 added regressions for nested line details and missing or blank payment IDs. `node --test --test-name-pattern='nested invoice line|missing or blank identifier' test/lifecycle.test.mjs` showed both regressions fail before the fixes. Both pass in the final suite.
- Final `npm test` reported 16 passed and 0 failed. `npm run lint` and `node --check src/billing/lifecycle.mjs` exited with status 0. `rg -n 'console\.log' src` returned no matches.

The lifecycle uses the current invoice supplied by the caller. Coordination across stale copies and cross-invoice payment ID uniqueness are responsibilities of any future storage or integration layer.
