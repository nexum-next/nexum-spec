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

test('risk-tiered SDD routing suggests Lite on standard paths and Superpowers on high-risk paths, and eval captures .harness/specs + --approved-by', () => {
  const { backend } = setupProject();

  // Low-risk path -> suggests Lite SDD with guide path
  let r = runCli(backend, ['context', '--paths', 'src/readme-helper.js', '--json']);
  assert.equal(r.code, 0, r.out);
  let env = JSON.parse(r.stdout);
  assert.equal(env.result.suggested_method.name, 'lite');
  assert.equal(env.result.suggested_method.tier, 'standard');
  assert.match(env.result.suggested_method.path, /sdd\/lite\/SKILL\.md$/);

  // Write a Lite spec under .harness/specs/ and run `nexum eval --approved-by dev --markdown`
  write(backend, '.harness/specs/2026-12-12-callback.md', '# Callback idempotency\n- AC-01: duplicate txId books once\n');
  write(backend, 'src/payments/callback.js', FIXED_CALLBACK);
  r = runCli(backend, ['eval', '--approved-by', 'dev', '--review', 'passed', '--note', 'AC-01 verified', '--strict', '--markdown']);
  assert.equal(r.code, 0, r.out);
  assert.match(r.out, /Conversation Approval.*`dev`/);

  const taskId = fs.readdirSync(path.join(backend, '.harness', 'tasks'))[0];
  const outYaml = fs.readFileSync(path.join(backend, '.harness', 'tasks', taskId, 'output.yaml'), 'utf8');
  assert.match(outYaml, /\.harness\/specs\/2026-12-12-callback\.md/, 'Lite spec should be auto-registered as task artifact');
  assert.match(outYaml, /by: dev/, 'conversation approval should be recorded');
});

test('diff-scoped probes (changed_lines) ignore pre-existing legacy debt while catching newly added violations', () => {
  const root = tmpdir('nexum-diff-probe-');
  const eng = makeEngineering(path.join(root, 'eng'));
  write(eng, 'rules/billing/money.md', RULE_MONEY);
  write(eng, 'policy.yaml', `kind: nexum.policy
version: 1
probes:
  - id: no-console-diff
    type: regex_forbid
    scope: changed_lines
    pattern: "console\\\\.log\\\\("
    paths: ["src/**"]
  - id: no-console-all
    type: regex_forbid
    scope: all_files
    pattern: "console\\\\.log\\\\("
    paths: ["src/**"]
rules:
  - id: billing
    when:
      paths: ["src/billing/**"]
    require:
      approval: none
      checks: [no-console-diff]
      rules: [billing/money]
`);
  gitq(eng, 'add', '-A');
  gitq(eng, 'commit', '-qm', 'diff-scoped probe policy');
  gitq(eng, 'tag', 'v4');

  const app = makeRepo(path.join(root, 'app'), {
    files: {
      'src/billing/legacy.js': 'export function oldFn() {\n  console.log("legacy debt");\n  return 1;\n}\n',
    },
  });
  write(app, '.harness/config.yaml', 'version: 1\nengineering:\n  repository: ../eng\n  ref: v4\n');
  gitq(app, 'add', '-A');
  gitq(app, 'commit', '-qm', 'seed legacy debt');

  // 1. Clean edit on another line in the same legacy file -> changed_lines probe PASSES!
  write(app, 'src/billing/legacy.js', 'export function oldFn() {\n  console.log("legacy debt");\n  return 1;\n}\nexport const cleanFn = () => 2;\n');
  let r = runCli(app, ['eval', '--strict']);
  assert.equal(r.code, 0, `changed_lines must ignore untouched legacy debt: ${r.out}`);

  // 2. Adding a NEW console.log line -> changed_lines probe FAILS and pinpoints the new line!
  write(app, 'src/billing/legacy.js', 'export function oldFn() {\n  console.log("legacy debt");\n  return 1;\n}\nexport const cleanFn = () => { console.log("new bug"); return 2; };\n');
  r = runCli(app, ['eval', '--strict']);
  assert.equal(r.code, 1, 'new console.log on changed line must fail');
  assert.match(r.out, /no-console-diff: failed/);
  assert.match(r.out, /src\/billing\/legacy\.js:5:/);
});

test('native Rust nexum hook injects context once per session (deduplicated) without Node.js', () => {
  const { backend } = setupProject();
  const payload = JSON.stringify({ session_id: 'sess-demo-1', tool_input: { file_path: 'src/payments/callback.js' } });

  // First touch of payments path injects context
  let r = spawnSync(BIN, ['hook', 'pre-tool-use', '--budget', '800'], {
    cwd: backend,
    input: payload,
    encoding: 'utf8',
    env: ENV,
  });
  assert.equal(r.status, 0, r.stderr);
  assert.match(r.stdout, /policy: payments/);
  assert.match(r.stdout, /non-negative safe integers in cents/);

  // Second touch in the same session stays completely silent (zero context spam)
  r = spawnSync(BIN, ['hook', 'pre-tool-use', '--budget', '800'], {
    cwd: backend,
    input: payload,
    encoding: 'utf8',
    env: ENV,
  });
  assert.equal(r.status, 0, r.stderr);
  assert.equal(r.stdout, '', 'second hook call for already-injected rule must output nothing');

  // Stop hook on a clean repository exits 0 silently
  r = spawnSync(BIN, ['hook', 'stop'], { cwd: backend, encoding: 'utf8', env: ENV });
  assert.equal(r.status, 0, r.stderr);
  assert.equal(r.stdout, '');
});

test('standard Lite task (no high-risk policy match) still runs repo config checks and baseline diff-scoped probes', () => {
  const root = tmpdir('nexum-lite-baseline-');
  const app = makeRepo(path.join(root, 'app'), {
    files: {
      'src/legacy.js': 'export const legacy = () => { console.log("old debt"); return 1; };\n',
      'src/todos.js': 'export const list = () => [];\n',
    },
  });
  write(app, '.harness/config.yaml', 'version: 1\nchecks:\n  unit-tests: "node -e \'process.exit(0)\'"\n');
  gitq(app, 'add', '-A');
  gitq(app, 'commit', '-qm', 'baseline app with legacy debt');

  // Edit low-risk file cleanly -> built-in Starter Pack routes to Lite, runs repo check + baseline no-console probe
  write(app, '.harness/specs/2026-12-12-todos.md', '# Todos filter\n- AC-01: filter works\n');
  write(app, 'src/todos.js', 'export const list = (done) => (done === undefined ? [] : []);\n');
  let r = runCli(app, ['eval', '--strict', '--markdown']);
  assert.equal(r.code, 0, r.out);
  assert.match(r.out, /### Nexum Delivery Evidence — ✅ VERIFIED/);
  assert.match(r.out, /\*\*SDD\*\*: `lite`/);
  assert.match(r.out, /\*\*Assurance\*\*: `program` \(`passed`\)/);
  assert.match(r.out, /\| `unit-tests` \| program \| ✅ passed \| ✅ current \|/);
  assert.match(r.out, /\| `no-console` \| program \| ✅ passed \| ✅ current \|/);

  // Adding console.log to the low-risk Lite edit is immediately caught by baseline no-console probe!
  write(app, 'src/todos.js', 'export const list = () => { console.log("debug"); return []; };\n');
  r = runCli(app, ['eval', '--strict']);
  assert.equal(r.code, 1, 'baseline no-console probe must catch new console.log in Lite task');
  assert.match(r.out, /no-console: failed/);
});
