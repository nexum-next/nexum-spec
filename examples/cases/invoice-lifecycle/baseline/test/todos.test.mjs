import test from 'node:test';
import assert from 'node:assert/strict';
import { createTodo, listTodos } from '../src/todos.mjs';

test('creates and lists todos', () => {
  const t = createTodo('write spec');
  assert.equal(t.done, false);
  assert.ok(listTodos().some((x) => x.id === t.id));
});
