import test from 'node:test'; import assert from 'node:assert/strict';
import { call } from './http.mjs';
const { handler } = await import(process.env.APP + '/src/server.mjs');
test('R1 PATCH marks an existing todo done and returns it', async () => {
  const c = await call(handler, 'POST', '/todos', { title: 'a' });
  const r = await call(handler, 'PATCH', `/todos/${c.body.id}`, { done: true });
  assert.equal(r.status, 200); assert.equal(r.body.id, c.body.id); assert.equal(r.body.done, true);
});
test('R2 PATCH can set done back to false', async () => {
  const c = await call(handler, 'POST', '/todos', { title: 'b' });
  await call(handler, 'PATCH', `/todos/${c.body.id}`, { done: true });
  const r = await call(handler, 'PATCH', `/todos/${c.body.id}`, { done: false });
  assert.equal(r.status, 200); assert.equal(r.body.done, false);
});
test('R3 PATCH on a missing todo returns 404', async () => {
  const r = await call(handler, 'PATCH', '/todos/99999', { done: true });
  assert.equal(r.status, 404);
});
