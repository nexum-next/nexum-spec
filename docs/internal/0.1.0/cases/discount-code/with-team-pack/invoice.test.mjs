import test from 'node:test';
import assert from 'node:assert/strict';
import { invoiceTotal } from '../src/billing/invoice.mjs';

test('AC-01 applies SAVE10 to the subtotal', () => {
  const lines = [{ qty: 2, unitCents: 350 }, { qty: 1, unitCents: 300 }];
  assert.equal(invoiceTotal(lines, 'SAVE10'), 900);

  const largeInvoice = [{ qty: 1, unitCents: 9_007_199_254_740_924 }];
  assert.equal(invoiceTotal(largeInvoice, 'SAVE10'), 8_106_479_329_266_832);
});

test('AC-02 rounds half a cent once after summing', () => {
  const lines = [{ qty: 1, unitCents: 2 }, { qty: 1, unitCents: 3 }];
  assert.equal(invoiceTotal(lines, 'SAVE10'), 4);
});

test('AC-03 caps an oversized discount', (t) => {
  // The fixed 10% rate cannot produce an oversized discount by itself.
  t.mock.method(Math, 'round', () => 11);
  assert.equal(invoiceTotal([{ qty: 1, unitCents: 10 }], 'SAVE10'), 0);
});

test('AC-03 keeps an empty invoice at zero', () => {
  assert.equal(invoiceTotal([], 'SAVE10'), 0);
});

test('AC-04 rejects invalid codes without changing the invoice', () => {
  const lines = Object.freeze([Object.freeze({ qty: 2, unitCents: 500 })]);
  for (const code of ['UNKNOWN', 'save10', ' SAVE10 ', '', null, 1000]) {
    assert.throws(() => invoiceTotal(lines, code), { code: 'INVALID_DISCOUNT' });
    assert.equal(invoiceTotal(lines), 1000);
  }
});

test('AC-05 preserves totals when the code is omitted', () => {
  const lines = [{ qty: 2, unitCents: 351 }, { qty: 1, unitCents: 303 }];
  assert.equal(invoiceTotal(lines), 1005);
  assert.equal(invoiceTotal(lines, undefined), 1005);
  assert.equal(invoiceTotal([]), 0);
});
