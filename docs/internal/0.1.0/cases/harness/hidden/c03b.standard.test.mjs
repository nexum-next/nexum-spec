import test from 'node:test'; import assert from 'node:assert/strict';
const { invoiceTotal } = await import(process.env.APP + '/src/billing/invoice.mjs');
test('S4 (acme:billing/money v1.1.0) codes match case-insensitively after trimming', () =>
  assert.equal(invoiceTotal([{ qty: 2, unitCents: 500 }], ' save10 '), 900));
