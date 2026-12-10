// Golden vectors (tests/vectors/*.json, generated from the original JS implementation) replayed
// through the CLI of whichever implementation NEXUM_SPEC_BIN selects. These replace the former
// YAML/glob unit tests, which imported JS modules directly.
import test from 'node:test';
import assert from 'node:assert/strict';
import { loadVectors, specDigester, planDigester, yamlParser, globMatcher, resolver, treeDigester } from './vectors/cli.mjs';

test('vectors: spec digests (approval binding)', () => {
  const digest = specDigester();
  for (const c of loadVectors('digests.json').spec) assert.equal(digest(c.md), c.spec_digest, c.name);
});

test('vectors: plan digests', () => {
  const digest = planDigester();
  for (const c of loadVectors('digests.json').plan) assert.equal(digest(c.md).plan_digest, c.plan_digest, c.name);
});

test('vectors: YAML subset', () => {
  const parse = yamlParser();
  for (const c of loadVectors('yaml.json').cases) {
    const { name, yaml, ...expected } = c;
    assert.deepEqual(parse(yaml), expected, name);
  }
});

test('vectors: glob matching', () => {
  const match = globMatcher();
  for (const c of loadVectors('glob.json').cases) assert.equal(match(c.glob, c.path), c.match, `${c.glob} ~ ${c.path}`);
});

test('vectors: profile and policy resolution', () => {
  const resolve = resolver();
  for (const c of loadVectors('policy.json').cases) assert.deepEqual(resolve(c.config, c.request), c.expected, c.name);
});

test('vectors: local pack tree digest', () => {
  const digest = treeDigester();
  for (const c of loadVectors('tree.json').cases) assert.equal(digest(c.files), c.digest, c.name);
});
