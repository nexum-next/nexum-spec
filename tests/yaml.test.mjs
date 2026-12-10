import test from 'node:test';
import assert from 'node:assert/strict';
import { parseYaml } from '../scripts/lib/yaml.mjs';
import { globToRegExp } from '../scripts/lib/util.mjs';

test('parses nested maps, sequences of maps, flow values and comments', () => {
  const doc = parseYaml(`
schema: nexum.project/v1   # trailing comment
name: "my app"
packs:
  - id: acme
    source: git@github.com:acme/pack.git
    ref: v1.0.0
policy:
- id: pay
  when: { paths: ["src/pay/**", src/x/*] }
  minimum_profile: strict
empty:
count: 3
ratio: 0.5
flag: false
quoted: 'it''s # not a comment'
`);
  assert.equal(doc.name, 'my app');
  assert.equal(doc.packs[0].source, 'git@github.com:acme/pack.git');
  assert.deepEqual(doc.policy[0].when.paths, ['src/pay/**', 'src/x/*']);
  assert.equal(doc.empty, null);
  assert.equal(doc.count, 3);
  assert.equal(doc.ratio, 0.5);
  assert.equal(doc.flag, false);
  assert.equal(doc.quoted, "it's # not a comment");
});

test('block scalars and nested sequences', () => {
  const doc = parseYaml(`note: |\n  a\n    b\n\n  c\nlist:\n  - - x\n    - y\n  -\n    k: v\n`);
  assert.equal(doc.note, 'a\n  b\n\nc\n');
  assert.deepEqual(doc.list, [['x', 'y'], { k: 'v' }]);
});

test('rejects duplicates, tabs and unsupported features', () => {
  assert.throws(() => parseYaml('a: 1\na: 2\n'), /duplicate key/);
  assert.throws(() => parseYaml('a:\n\t- x\n'), /tabs/);
  assert.throws(() => parseYaml('a: &x 1\n'), /not supported/);
});

test('glob matching', () => {
  assert.ok(globToRegExp('src/payments/**').test('src/payments/a/b.js'));
  assert.ok(globToRegExp('**/migrations/**').test('db/migrations/001.sql'));
  assert.ok(globToRegExp('**/migrations/**').test('migrations/001.sql'));
  assert.ok(!globToRegExp('src/*.js').test('src/a/b.js'));
  assert.ok(globToRegExp('src/*.js').test('src/a.js'));
});
