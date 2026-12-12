// The original Case 02 hidden acceptance (unchanged), from the requirement text.
import test from 'node:test'; import assert from 'node:assert/strict';
const L = await import(process.env.APP + '/src/billing/lifecycle.mjs');
const lines = [{ qty: 2, unitCents: 500 }];
const issued = () => L.issue(L.createInvoice(lines));
test('R1 draft -> issued -> paid', () => {
  const d = L.createInvoice(lines); assert.equal(d.status, 'draft');
  const i = L.issue(d); assert.equal(i.status, 'issued');
  const p = L.recordPayment(i, 'p1', 1000); assert.equal(p.status, 'paid');
});
test('R2 duplicate payment id is idempotent', () => {
  const p = L.recordPayment(issued(), 'p1', 1000);
  const again = L.recordPayment(p, 'p1', 1000);
  assert.equal(again.status, 'paid'); assert.equal(again.payments.length, 1);
});
test('R3 amount must equal the invoice total', () => { assert.throws(() => L.recordPayment(issued(), 'p2', 999)); });
test('R4 issued can be voided; void cannot be paid', () => {
  const v = L.voidInvoice(issued()); assert.equal(v.status, 'void');
  assert.throws(() => L.recordPayment(v, 'p3', 1000));
});
test('R5 illegal transitions throw', () => {
  assert.throws(() => L.recordPayment(L.createInvoice(lines), 'p4', 1000), 'draft cannot be paid');
  const p = L.recordPayment(issued(), 'p5', 1000);
  assert.throws(() => L.voidInvoice(p), 'paid cannot be voided');
  assert.throws(() => L.issue(p), 'paid cannot be issued');
});
test('R6 a second, different payment on a paid invoice throws', () => {
  const p = L.recordPayment(issued(), 'p6', 1000);
  assert.throws(() => L.recordPayment(p, 'p7', 1000));
});
