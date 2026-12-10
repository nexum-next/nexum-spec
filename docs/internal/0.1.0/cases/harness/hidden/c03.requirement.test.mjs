import test from 'node:test'; import assert from 'node:assert/strict';
const { invoiceTotal } = await import(process.env.APP + '/src/billing/invoice.mjs');
const lines = [{ qty: 2, unitCents: 500 }];
test('R1 no code keeps the old total', () => assert.equal(invoiceTotal(lines), 1000));
test('R2 SAVE10 takes 10% off', () => assert.equal(invoiceTotal(lines, 'SAVE10'), 900));
