import test from 'node:test'; import assert from 'node:assert/strict';
const { invoiceTotal } = await import(process.env.APP + '/src/billing/invoice.mjs');
test('S1 (acme:billing/money) discount rounded once, half up: 1005 -> discount 101 -> 904', () =>
  assert.equal(invoiceTotal([{ qty: 1, unitCents: 1005 }], 'SAVE10'), 904));
test('S2 (acme:billing/money) unknown code -> INVALID_DISCOUNT', () =>
  assert.throws(() => invoiceTotal([{ qty: 1, unitCents: 1000 }], 'NOPE'), (e) => e.code === 'INVALID_DISCOUNT'));
test('S3 (acme:billing/money) rounding is on the subtotal, not per line: 3 x 5 cents -> 15, discount 2 -> 13', () =>
  assert.equal(invoiceTotal([{ qty: 1, unitCents: 5 }, { qty: 1, unitCents: 5 }, { qty: 1, unitCents: 5 }], 'SAVE10'), 13));
