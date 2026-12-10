// Generated contract.json / evidence.json must conform to the published schemas
// (the compatibility contract with Nexum Coding Harness).
import test from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';
import { PLUGIN, makeRepo, nexum, newTask, write, read, LITE_SPEC } from './helpers.mjs';

function validate(schema, value, root = schema, at = '$') {
  const errs = [];
  if (schema.$ref) return validate(schema.$ref.split('/').slice(1).reduce((o, k) => o[k], root), value, root, at);
  const types = schema.type ? [].concat(schema.type) : null;
  const typeOf = (v) => (v === null ? 'null' : Array.isArray(v) ? 'array' : Number.isInteger(v) ? 'integer' : typeof v);
  if (types && !types.some((t) => t === typeOf(value) || (t === 'number' && typeof value === 'number'))) return [`${at}: expected ${types}, got ${typeOf(value)}`];
  if ('const' in schema && value !== schema.const) errs.push(`${at}: expected ${schema.const}`);
  if (schema.enum && !schema.enum.includes(value)) errs.push(`${at}: ${JSON.stringify(value)} not in ${schema.enum}`);
  if (schema.pattern && typeof value === 'string' && !new RegExp(schema.pattern).test(value)) errs.push(`${at}: does not match ${schema.pattern}`);
  if (schema.minLength && typeof value === 'string' && value.length < schema.minLength) errs.push(`${at}: too short`);
  if (value && typeof value === 'object' && !Array.isArray(value)) {
    for (const k of schema.required || []) if (!(k in value)) errs.push(`${at}: missing ${k}`);
    for (const [k, s] of Object.entries(schema.properties || {})) if (k in value) errs.push(...validate(s, value[k], root, `${at}.${k}`));
    if (schema.additionalProperties === false) for (const k of Object.keys(value)) if (!(schema.properties || {})[k]) errs.push(`${at}: unexpected ${k}`);
    if (schema.additionalProperties && typeof schema.additionalProperties === 'object') for (const [k, v] of Object.entries(value)) errs.push(...validate(schema.additionalProperties, v, root, `${at}.${k}`));
  }
  if (Array.isArray(value) && schema.items) value.forEach((v, i) => errs.push(...validate(schema.items, v, root, `${at}[${i}]`)));
  return errs;
}

const load = (f) => JSON.parse(fs.readFileSync(path.join(PLUGIN, 'schemas', f), 'utf8'));

test('contract and evidence conform to the published schemas', () => {
  const root = makeRepo();
  const id = newTask(root, '--title', 'Schema check', '--slug', 'schema', '--paths', 'src/app.js');
  write(root, `.nexum/tasks/${id}/spec.md`, LITE_SPEC.replace('- AC-01: cmd:test', '- AC-01: manual: look'));
  nexum(root, 'verify', id, '--manual', 'AC-01', '--note', 'ok', '--by', 'bob');
  nexum(root, 'status', id, 'implementing');
  assert.equal(nexum(root, 'verify', id).code, 0);
  assert.equal(nexum(root, 'status', id, 'done').code, 0);
  const contract = JSON.parse(read(root, `.nexum/tasks/${id}/contract.json`));
  const evidence = JSON.parse(read(root, `.nexum/tasks/${id}/evidence.json`));
  assert.deepEqual(validate(load('contract.schema.json'), contract), []);
  assert.deepEqual(validate(load('evidence.schema.json'), evidence), []);

  const sid = newTask(root, '--title', 'Strict', '--slug', 'strict', '--paths', 'src/payments/pay.js');
  assert.deepEqual(validate(load('contract.schema.json'), JSON.parse(read(root, `.nexum/tasks/${sid}/contract.json`))), []);
});
