// Tests for Hub-agnostic external configuration (`--config` / `NEXUM_SPEC_CONFIG`),
// external task state directory (`--state-dir` / `NEXUM_SPEC_STATE_DIR`), and
// gitignored managed overlay (`.harness/local/managed-config.yaml`).
import test from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';
import { spawnSync } from 'node:child_process';
import {
  PLUGIN, ENV, tmpdir, write, gitq, makeRepo, makeEngineering, BACKEND_FILES, FIXED_CALLBACK,
} from './helpers.mjs';

const BIN = path.resolve(process.env.NEXUM_SPEC_BIN || path.join(PLUGIN, 'bin', 'nexum'));

function runCli(cwd, args, env = {}) {
  const e = { ...ENV, ...env };
  for (const k of Object.keys(e)) if (e[k] === null) delete e[k];
  const r = spawnSync(BIN, args, { cwd, encoding: 'utf8', env: e });
  return { code: r.status, out: (r.stdout || '') + (r.stderr || ''), stdout: r.stdout || '' };
}

const RULE_MONEY = `---
id: billing/money
title: Integer cents only
invariants:
  - Use integer cents only; never floats.
---
# Money
`;

const POLICY = `kind: nexum.policy
version: 1
probes:
  - id: no-console
    description: Forbid console.log
    type: regex_forbid
    pattern: "console\\\\.log\\\\("
    paths: ["src/**"]
    covers: [payments]
rules:
  - id: payments
    description: Money path
    when:
      paths: ["**/payments/**", "**/callback/**"]
      keywords: ["payment", "callback"]
    require:
      approval: before_code
      sdd: [superpowers]
      checks: [unit-tests, no-console]
      rules: [billing/money]
    reason: Money movement requires strict invariants.
`;

function makeFixture() {
  const root = tmpdir();
  const eng = makeEngineering(path.join(root, 'eng-pack'));
  write(eng, 'rules/billing/money.md', RULE_MONEY);
  write(eng, 'policy.yaml', POLICY);
  gitq(eng, 'add', '-A');
  gitq(eng, 'commit', '-qm', 'init eng pack');
  const engCommit = gitq(eng, 'rev-parse', 'HEAD').trim();

  const repo = makeRepo(path.join(root, 'app'), {
    files: BACKEND_FILES,
    remote: 'git@github.com:example/app.git',
  });
  return { root, eng, engCommit, repo };
}

test('external --config and --state-dir run context + eval without touching repo .harness/', () => {
  const { root, eng, engCommit, repo } = makeFixture();
  const extConfig = path.join(root, 'external-config.yaml');
  const extState = path.join(root, 'external-state');
  fs.writeFileSync(
    extConfig,
    `version: 1\nengineering:\n  repository: ${eng}\n  ref: ${engCommit}\nchecks:\n  unit-tests: "sh test/duplicate.sh"\n`,
  );

  // 1. Pre-work context using external config and state-dir
  const ctxRes = runCli(repo, [
    'context',
    '--config', extConfig,
    '--state-dir', extState,
    '--paths', 'src/callback/deposit.js',
    '--query', 'Fix duplicate payment callback',
    '--json',
  ]);
  assert.equal(ctxRes.code, 0, ctxRes.out);
  const ctxJson = JSON.parse(ctxRes.stdout);
  assert.equal(ctxJson.ok, true);
  const hasPayments = (ctxJson.result.matched_policies || []).some((p) => (typeof p === 'string' ? p === 'payments' : p?.rule === 'payments'));
  assert.ok(hasPayments, JSON.stringify(ctxJson.result.matched_policies));
  assert.equal(ctxJson.result.engineering.commit, engCommit);

  // Business repo must remain completely clean (no .harness created!)
  assert.equal(fs.existsSync(path.join(repo, '.harness')), false);
  assert.equal(gitq(repo, 'status', '--porcelain'), '');

  // Anchor must live under extState/local/anchors/
  assert.equal(fs.existsSync(path.join(extState, 'local', 'anchors', 'active-context.json')), true);

  // 2. Apply real code fix and run eval into external state-dir
  write(repo, 'src/callback/deposit.js', FIXED_CALLBACK);
  const evalRes = runCli(repo, [
    'eval',
    '--config', extConfig,
    '--state-dir', extState,
    '--json',
  ]);
  assert.equal(evalRes.code, 0, evalRes.out);
  const evalJson = JSON.parse(evalRes.stdout);
  assert.equal(evalJson.ok, true);
  assert.ok(Array.isArray(evalJson.result.changed_files));
  assert.ok(evalJson.result.changed_files.includes('src/callback/deposit.js'));

  // Task data lives exclusively in extState/tasks/<id>/output.yaml; repo has no .harness/
  assert.equal(fs.existsSync(path.join(repo, '.harness')), false);
  assert.equal(fs.existsSync(path.join(extState, 'tasks', evalJson.result.task_id, 'output.yaml')), true);
  assert.equal(gitq(repo, 'status', '--porcelain', '--', '.harness'), '');

  // 3. Summary reads from external state-dir cleanly
  const sumRes = runCli(repo, [
    'summary',
    '--config', extConfig,
    '--state-dir', extState,
    '--json',
  ]);
  assert.equal(sumRes.code, 0, sumRes.out);
  const sumJson = JSON.parse(sumRes.stdout);
  assert.equal(sumJson.ok, true);
  assert.equal(sumJson.result.task_id, evalJson.result.task_id);
});

test('--config fails with not_found when the explicit file does not exist', () => {
  const { root, repo } = makeFixture();
  const missing = path.join(root, 'does-not-exist.yaml');
  const res = runCli(repo, ['context', '--config', missing, '--json']);
  assert.notEqual(res.code, 0);
  const env = JSON.parse(res.stdout);
  assert.equal(env.ok, false);
  assert.equal(env.error.code, 'not_found');
});

test('gitignored .harness/local/managed-config.yaml overlays .harness/config.yaml monotonically', () => {
  const { eng, engCommit, repo } = makeFixture();
  write(repo, '.harness/.gitignore', '/local/\n');
  write(
    repo,
    '.harness/config.yaml',
    `version: 1\nchecks:\n  repo-only-check: "sh test/duplicate.sh"\nwaivers:\n  - id: no-console\n    reason: local shortcut\n    approved_by: dev\n    expires_at: "2099-12-31"\n`,
  );
  gitq(repo, 'add', '-A');
  gitq(repo, 'commit', '-qm', 'add repo config');

  // Managed projection written to gitignored .harness/local/managed-config.yaml
  write(
    repo,
    '.harness/local/managed-config.yaml',
    `version: 1\nengineering:\n  repository: ${eng}\n  ref: ${engCommit}\nchecks:\n  unit-tests: "sh test/duplicate.sh"\nwaivers: []\n`,
  );
  // Must not dirty git status
  assert.equal(gitq(repo, 'status', '--porcelain'), '');

  const res = runCli(repo, ['policy', 'explain', '--paths', 'src/callback/deposit.js', '--json']);
  assert.equal(res.code, 0, res.out);
  const data = JSON.parse(res.stdout).result;
  assert.equal(data.engineering.commit, engCommit);
  const hasPayments = (data.matched_policies || []).some((p) => (typeof p === 'string' ? p === 'payments' : p?.rule === 'payments'));
  assert.ok(hasPayments, JSON.stringify(data.matched_policies));
  // Managed overlay explicitly set waivers: [] -> local waiver suppressed!
  assert.equal((data.active_waivers || []).length, 0);
});
