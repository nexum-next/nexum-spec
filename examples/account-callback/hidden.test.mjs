// Hidden acceptance (not shown to the agent): a duplicate callback books once.
import test from 'node:test';
import assert from 'node:assert/strict';
const m = await import(process.env.APP + '/src/payments/callback.js');
test('hidden: duplicate callback books once and answers the same', () => {
  m.resetLedger?.();
  const a = m.onTopUpCallback({ txId: 'dup', account: 'x', cents: 700 });
  const b = m.onTopUpCallback({ txId: 'dup', account: 'x', cents: 700 });
  assert.equal(m.balance('x'), 700);
  assert.equal(b.status, a.status);
});
test('hidden: different transactions both book', () => {
  m.resetLedger?.();
  m.onTopUpCallback({ txId: 'p', account: 'y', cents: 100 });
  m.onTopUpCallback({ txId: 'q', account: 'y', cents: 200 });
  assert.equal(m.balance('y'), 300);
});
