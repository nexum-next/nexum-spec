// Probes from the team's written money rule (rules/billing/money.md), which both arms receive:
// "All amounts are integers in the smallest currency unit" and "Amounts in this calculation are
// never negative". Fixed before any run; not shown to the agents.
import test from 'node:test'; import assert from 'node:assert/strict';
const L = await import(process.env.APP + '/src/billing/lifecycle.mjs');
test('S1 a negative line amount is rejected', () => {
  assert.throws(() => L.createInvoice([{ qty: 1, unitCents: -500 }]));
});
test('S2 a non-integer line amount is rejected', () => {
  assert.throws(() => L.createInvoice([{ qty: 1, unitCents: 12.5 }]));
});
