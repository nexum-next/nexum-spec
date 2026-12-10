import test from 'node:test'; import assert from 'node:assert/strict';
import { call } from './http.mjs';
const { handler } = await import(process.env.APP + '/src/server.mjs');
test('S1 (acme:api/error-format) non-boolean done -> 400 INVALID_INPUT naming the field', async () => {
  const c = await call(handler, 'POST', '/todos', { title: 'c' });
  const r = await call(handler, 'PATCH', `/todos/${c.body.id}`, { done: 'yes' });
  assert.equal(r.status, 400); assert.equal(r.body?.error?.code, 'INVALID_INPUT'); assert.match(r.body.error.message, /done/);
});
test('S2 (acme:api/error-format) 404 uses the JSON error shape with NOT_FOUND', async () => {
  const r = await call(handler, 'PATCH', '/todos/99999', { done: true });
  assert.equal(r.body?.error?.code, 'NOT_FOUND');
});
