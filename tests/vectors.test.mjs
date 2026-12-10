// Golden digest vectors (tests/vectors/digests.json, generated from the 0.1.0 JS implementation)
// through the digest command, plus artifact digests.
import test from 'node:test';
import assert from 'node:assert/strict';
import crypto from 'node:crypto';
import { tmpdir, write, ok } from './helpers.mjs';
import fs from 'node:fs';
import path from 'node:path';

const V = JSON.parse(fs.readFileSync(path.join(path.dirname(new URL(import.meta.url).pathname), 'vectors', 'digests.json'), 'utf8'));

test('vectors: 0.1.0 spec contract and plan digests', () => {
  const dir = tmpdir();
  for (const c of V.spec) assert.equal(ok(dir, 'digest', { kind: 'spec_contract', text: c.md }).digest, c.spec_digest, c.name);
  for (const c of V.plan) assert.equal(ok(dir, 'digest', { kind: 'plan', text: c.md }).digest, c.plan_digest, c.name);
});

test('artifact digests are sha256 of the file bytes', () => {
  const dir = tmpdir();
  const bytes = Buffer.from('﻿# 方案\r\n\x00binary\xff', 'binary');
  fs.writeFileSync(path.join(dir, 'a.bin'), bytes);
  assert.equal(ok(dir, 'digest', { kind: 'file', path: 'a.bin' }).digest, 'sha256:' + crypto.createHash('sha256').update(bytes).digest('hex'));
  assert.equal(ok(dir, 'digest', { kind: 'file', path: 'missing' }).digest, null);
  write(dir, 'x', '');
});
