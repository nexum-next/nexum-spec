import test from 'node:test';
import assert from 'node:assert/strict';
import { invoiceTotal } from '../src/billing/invoice.mjs';

const lines = Object.freeze([
  Object.freeze({ qty: 2, unitCents: 300 }),
  Object.freeze({ qty: 1, unitCents: 400 }),
]);

test('AC-01 SAVE10 discounts the full subtotal', () => {
  assert.equal(invoiceTotal(lines, 'SAVE10'), 900);
  assert.equal(invoiceTotal(lines, 'SAVE10'), 900);
});

test('AC-02 omitted code preserves the subtotal', () => {
  assert.equal(invoiceTotal(lines), 1000);
  assert.equal(invoiceTotal(lines, undefined), 1000);
  assert.equal(invoiceTotal([]), 0);
});

test('AC-03 nonmatching codes preserve the subtotal', () => {
  for (const code of ['OTHER', '', 'save10', ' SAVE10', 'SAVE10 ', null, 10, ['SAVE10']]) {
    assert.equal(invoiceTotal(lines, code), 1000);
  }
});

test('AC-04 rounds the discounted subtotal once to whole cents', () => {
  for (const [subtotal, expected] of [
    [104, 94],
    [105, 95],
    [106, 95],
    [9_007_199_254_740_986, 8_106_479_329_266_887],
  ]) {
    assert.equal(invoiceTotal([{ qty: 1, unitCents: subtotal }], 'SAVE10'), expected);
  }
  assert.equal(invoiceTotal([{ qty: 1, unitCents: 6 }, { qty: 1, unitCents: 6 }], 'SAVE10'), 11);
});

test('AC-05 preserves noneligible subtotals', () => {
  assert.equal(invoiceTotal([], 'SAVE10'), 0);
  for (const subtotal of [0, -100, 10.5, Number.MAX_SAFE_INTEGER + 1]) {
    assert.equal(invoiceTotal([{ qty: 1, unitCents: subtotal }], 'SAVE10'), subtotal);
  }
});
