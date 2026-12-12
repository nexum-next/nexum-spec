// Commercial Context + Eval + Trust-Fix test suite:
// - L0/L1 rule invariants, keyword+path routing, token budget (`nexum context`)
// - Portable probes, repo-level `.harness/config.yaml` checks, waivers, `tree_ignore`
// - Fail-closed `current: null` (`verification.unverified_tree`) & `policy.review_missing`
// - Standalone `nexum eval` (text, --markdown, --strict) + `nexum summary --markdown`
// - `nexum assets lint` & `nexum policy explain`
import test from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';
import { spawnSync } from 'node:child_process';
import {
  PLUGIN, ENV, tmpdir, write, gitq, ok, events, makeRepo, makeEngineering, BACKEND_FILES, FIXED_CALLBACK,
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
title: Money is non-negative integer cents
invariants:
  - All amounts, unit prices and totals are non-negative safe integers in cents.
  - Never use floating-point arithmetic for money.
  - Round at most once per subtotal.
---

# Money rules (L1 details)
Detailed background and examples.
`;

const POLICY = `kind: nexum.policy
version: 1
probes:
  - id: no-console
    description: Forbid console.log in src
    type: regex_forbid
    pattern: "console\\\\.log\\\\("
    paths: ["src/**"]
    covers: [payments]
rules:
  - id: payments
    description: Money movement
    when:
      paths: ["**/payments/**", "**/billing/**"]
      keywords: ["invoice", "payment", "账单"]
    require:
      approval: none
      checks: [unit-tests, no-console]
      rules: [billing/money]
      skills: [payment-review]
      tree_ignore: ["docs/superpowers/plans/**"]
      review: independent
    reason: Money code requires strict integer-cent invariants.
`;

function setupProject({ configExtra = '' } = {}) {
  const root = tmpdir();
  const eng = makeEngineering(path.join(root, 'team-engineering'));
  write(eng, 'rules/billing/money.md', RULE_MONEY);
  write(eng, 'skills/payment-review/SKILL.md', '---\nname: payment-review\ndescription: Payment checklist\n---\n# Payment review\n');
  write(eng, 'policy.yaml', POLICY);
  gitq(eng, 'add', '-A');
  gitq(eng, 'commit', '-qm', 'commercial context+eval policy');
  gitq(eng, 'tag', 'v3');

  const backend = makeRepo(path.join(root, 'backend'), { files: BACKEND_FILES, remote: 'git@github.com:example/backend.git' });
  write(
    backend,
    '.harness/config.yaml',
    `version: 1\nengineering:\n  repository: ../team-engineering\n  ref: v3\nchecks:\n  unit-tests: "sh test/duplicate.sh"\n${configExtra}`,
  );
  gitq(backend, 'add', '-A');
  gitq(backend, 'commit', '-qm', 'connect engineering + repo check map');
  return { root, eng, backend };
}

test('nexum context routes by paths or keywords, extracts L0 invariants within budget, and writes nothing', () => {
  const { backend } = setupProject();

  // Pre-code keyword routing (no files changed yet)
  let r = runCli(backend, ['context', '--query', '为账单增加生命周期']);
  assert.equal(r.code, 0, r.out);
  assert.match(r.out, /policy: payments/);
  assert.match(r.out, /\[billing\/money\]/);
  assert.match(r.out, /non-negative safe integers in cents/);
  assert.match(r.out, /Skill payment-review:/);
  assert.match(r.out, /unit-tests \(repo command: `sh test\/duplicate\.sh`\)/);
  assert.match(r.out, /no-console \(probe:/);
  assert.match(r.out, /independent-review \(rubric:/);
  assert.ok(!fs.existsSync(path.join(backend, '.harness', 'tasks')), 'context is strictly read-only');

  // Path routing + --json envelope + tight budget truncation
  r = runCli(backend, ['context', '--paths', 'src/payments/callback.js', '--budget', '100', '--json']);
  assert.equal(r.code, 0, r.out);
  const env = JSON.parse(r.stdout);
  assert.equal(env.ok, true);
  assert.equal(env.result.matched_policies[0].rule, 'payments');
  assert.equal(env.result.independent_review, true);
});

test('nexum eval runs portable probes + repo checks, honors tree_ignore, enforces review closure, and renders PR summary', () => {
  const { backend } = setupProject();
  write(backend, 'src/payments/callback.js', FIXED_CALLBACK + '\nconsole.log("debug");\n');

  // Strict mode fails when portable probe `no-console` catches console.log AND review is missing
  let r = runCli(backend, ['eval', '--strict']);
  assert.equal(r.code, 1, r.out);
  assert.match(r.out, /no-console: failed/);
  assert.match(r.out, /policy\.review_missing/);
  assert.match(r.out, /policy\.check_missing/);

  // Fix code, add a Superpowers plan doc, and pass --review passed
  write(backend, 'src/payments/callback.js', FIXED_CALLBACK);
  write(backend, 'docs/superpowers/plans/2026-12-12-pay.md', '# Plan\n- [ ] done\n');
  r = runCli(backend, ['eval', '--review', 'passed', '--note', 'AC-01 and money invariants verified', '--strict', '--markdown']);
  assert.equal(r.code, 0, r.out);
  assert.match(r.out, /### Nexum Delivery Evidence — `policy: payments` ✅ MET/);
  assert.match(r.out, /\| `unit-tests` \| program \| ✅ passed \| ✅ current \|/);
  assert.match(r.out, /\| `no-console` \| program \| ✅ passed \| ✅ current \|/);
  assert.match(r.out, /\| `independent-review` \| agent \| ✅ passed \| ✅ current \|/);

  // Ticking a checkbox in docs/superpowers/plans/** (in tree_ignore) keeps code checks fresh!
  write(backend, 'docs/superpowers/plans/2026-12-12-pay.md', '# Plan\n- [x] done\n');
  const taskIds = fs.readdirSync(path.join(backend, '.harness', 'tasks')).sort();
  assert.equal(taskIds.length, 1, 're-running nexum eval on same base reuses one task with Run 2');
  const taskId = taskIds.pop();
  let chk = ok(backend, 'check', { task_id: taskId });
  let codes = chk.tasks[0].findings.map((f) => f.code);
  assert.ok(!codes.includes('verification.stale'), `plan edit should be ignored, got: ${codes}`);

  // Editing actual code triggers verification.stale + policy.check_missing
  write(backend, 'src/payments/callback.js', FIXED_CALLBACK + '\n// code tamper\n');
  chk = ok(backend, 'check', { task_id: taskId });
  codes = chk.tasks[0].findings.map((f) => f.code);
  assert.ok(codes.includes('verification.stale') && codes.includes('policy.check_missing'), `expected stale + missing, got: ${codes}`);

  // Standalone `nexum summary --markdown` reflects the findings cleanly
  r = runCli(backend, ['summary', '--markdown']);
  assert.equal(r.code, 0, r.out);
  assert.match(r.out, /⚠️ OPEN/);
  assert.match(r.out, /`verification\.stale`/);
});

test('fail-closed on missing tree snapshot and time-bounded waivers (active vs expired)', () => {
  // Active waiver suppresses review_missing and emits waiver.active
  const { backend } = setupProject({
    configExtra: `waivers:\n  - id: independent-review\n    reason: hotfix single-dev weekend\n    approved_by: eng-lead\n    expires_at: "2099-12-31"\n  - id: old-rule\n    reason: legacy exception\n    approved_by: eng-lead\n    expires_at: "2020-01-01"\n`,
  });
  write(backend, 'src/payments/callback.js', FIXED_CALLBACK);
  const r = runCli(backend, ['eval']);
  assert.equal(r.code, 0, r.out);
  const taskId = fs.readdirSync(path.join(backend, '.harness', 'tasks'))[0];
  let chk = ok(backend, 'check', { task_id: taskId });
  let codes = chk.tasks[0].findings.map((f) => f.code);
  assert.ok(codes.includes('waiver.active'), `expected waiver.active, got ${codes}`);
  assert.ok(codes.includes('waiver.expired'), `expected waiver.expired, got ${codes}`);
  assert.ok(!codes.includes('policy.review_missing'), `active waiver should cover independent-review, got ${codes}`);

  // Fail-closed test: strip `tree` from verification.completed events in runs/*.jsonl
  const runsDir = path.join(backend, '.harness', 'tasks', taskId, 'runs');
  for (const f of fs.readdirSync(runsDir)) {
    const p = path.join(runsDir, f);
    const lines = fs.readFileSync(p, 'utf8').split('\n').filter(Boolean).map((line) => {
      const ev = JSON.parse(line);
      if (ev.type === 'verification.completed' && ev.data.candidate) {
        delete ev.data.candidate.tree;
      }
      return JSON.stringify(ev);
    });
    fs.writeFileSync(p, lines.join('\n') + '\n');
  }
  chk = ok(backend, 'check', { task_id: taskId });
  codes = chk.tasks[0].findings.map((f) => f.code);
  assert.ok(codes.includes('verification.unverified_tree'), `expected verification.unverified_tree, got ${codes}`);
  assert.ok(codes.includes('policy.check_missing'), `missing tree must fail closed, got ${codes}`);
});

test('nexum assets lint validates asset repo and nexum policy explain previews matches', () => {
  const { eng, backend } = setupProject();
  let r = runCli(eng, ['assets', 'lint']);
  assert.equal(r.code, 0, r.out);
  assert.match(r.out, /ok \(/);

  // Broken require.rules reference fails lint with exit 1
  const brokenDir = tmpdir('nexum-broken-assets-');
  write(brokenDir, 'policy.yaml', POLICY.replace('rules: [billing/money]', 'rules: [does/not-exist]'));
  r = runCli(brokenDir, ['assets', 'lint']);
  assert.equal(r.code, 1, r.out);
  assert.match(r.out, /unknown rule "does\/not-exist"/);

  // policy explain works from business repo
  r = runCli(backend, ['policy', 'explain', '--paths', 'src/billing/lifecycle.mjs', '--json']);
  assert.equal(r.code, 0, r.out);
  const parsed = JSON.parse(r.stdout);
  assert.equal(parsed.ok, true);
  assert.equal(parsed.result.matched_policies[0].rule, 'payments');
});
