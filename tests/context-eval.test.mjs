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

test('risk-tiered SDD routing suggests native (Lite SDD) on standard paths with zero domain noise, and Superpowers on high-risk paths', () => {
  const { backend } = setupProject();

  // Low-risk path -> suggests native (Lite SDD), injects ONLY baseline (no billing/money or payment-review leak!)
  let r = runCli(backend, ['context', '--paths', 'src/readme-helper.js', '--json']);
  assert.equal(r.code, 0, r.out);
  let env = JSON.parse(r.stdout);
  assert.equal(env.result.suggested_method.name, 'native');
  assert.equal(env.result.suggested_method.tier, 'standard');
  assert.equal(env.result.suggested_method.entry, 'host:native');
  assert.equal(env.result.suggested_method.path, null);
  assert.deepEqual(env.result.invariants.map((g) => g.id), ['baseline'], 'standard path must not leak domain rules');
  assert.deepEqual(env.result.skills, [], 'standard path must not leak domain skills');

  // Optional spec under .harness/specs/ is auto-registered and `--approved-by` is recorded
  write(backend, '.harness/specs/2026-12-12-callback.md', '# Callback idempotency\n- duplicate txId books once\n');
  write(backend, 'src/payments/callback.js', FIXED_CALLBACK);
  r = runCli(backend, ['eval', '--approved-by', 'dev', '--review', 'passed', '--note', 'verified', '--strict', '--markdown']);
  assert.equal(r.code, 0, r.out);
  assert.match(r.out, /Conversation Approval.*`dev`/);

  const taskId = fs.readdirSync(path.join(backend, '.harness', 'tasks'))[0];
  const outYaml = fs.readFileSync(path.join(backend, '.harness', 'tasks', taskId, 'output.yaml'), 'utf8');
  assert.match(outYaml, /\.harness\/specs\/2026-12-12-callback\.md/, 'new spec should be auto-registered as task artifact');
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

test('standard Lite task (native SDD, no high-risk policy match) runs repo config checks, baseline probes, and honors default tree_ignore', () => {
  const root = tmpdir('nexum-lite-baseline-');
  const app = makeRepo(path.join(root, 'app'), {
    files: {
      'src/legacy.js': 'export const legacy = () => { console.log("old debt"); return 1; };\n',
      'src/todos.js': 'export const list = () => [];\n',
      '.harness/specs/2026-01-01-historical.md': '# Historical spec\n',
    },
  });
  write(app, '.harness/config.yaml', 'version: 1\nchecks:\n  unit-tests: "node -e \'process.exit(0)\'"\n');
  gitq(app, 'add', '-A');
  gitq(app, 'commit', '-qm', 'baseline app with legacy debt and historical spec');

  // Edit low-risk file cleanly -> built-in Starter Pack uses native SDD, runs repo check + baseline no-console probe
  write(app, '.harness/specs/2026-12-13-todos.md', '# Todos filter\n');
  write(app, 'src/todos.js', 'export const list = (done) => (done === undefined ? [] : []);\n');
  let r = runCli(app, ['eval', '--strict', '--markdown']);
  assert.equal(r.code, 0, r.out);
  assert.match(r.out, /### Nexum Delivery Evidence — ✅ VERIFIED/);
  assert.match(r.out, /\*\*SDD\*\*: `native`/);
  assert.match(r.out, /\*\*Assurance\*\*: `program` \(`passed`\)/);
  assert.match(r.out, /\| `unit-tests` \| program \| ✅ passed \| ✅ current \|/);
  assert.match(r.out, /\| `no-console` \| program \| ✅ passed \| ✅ current \|/);

  // Historical spec must NOT leak into this task's artifacts; editing new spec must NOT stale code checks
  const taskId = fs.readdirSync(path.join(app, '.harness', 'tasks'))[0];
  const outYaml = fs.readFileSync(path.join(app, '.harness', 'tasks', taskId, 'output.yaml'), 'utf8');
  assert.match(outYaml, /2026-12-13-todos\.md/);
  assert.doesNotMatch(outYaml, /2026-01-01-historical\.md/, 'historical spec must not be registered');
  write(app, '.harness/specs/2026-12-13-todos.md', '# Todos filter\nUpdated note\n');
  const chkAfterDocEdit = ok(app, 'check', { task_id: taskId });
  assert.ok(!chkAfterDocEdit.tasks[0].findings.some((f) => f.code === 'verification.stale'), 'default tree_ignore must protect doc edits');

  // Adding console.log to the low-risk edit is immediately caught by baseline no-console probe!
  write(app, 'src/todos.js', 'export const list = () => { console.log("debug"); return []; };\n');
  r = runCli(app, ['eval', '--strict']);
  assert.equal(r.code, 1, 'baseline no-console probe must catch new console.log in native Lite task');
  assert.match(r.out, /no-console: failed/);
});

test('local session anchor preserves pre-work base_commit, query title, and catches violations across mid-task git commits', () => {
  const root = tmpdir('nexum-anchor-commit-');
  const app = makeRepo(path.join(root, 'app'), {
    files: { 'src/login.js': 'export const login = () => true;\n' },
  });
  const baseHead = gitq(app, 'rev-parse', 'HEAD').trim();

  // 1. Pre-work context records anchor without creating .harness/tasks/
  let r = runCli(app, ['context', '--paths', 'src/login.js', '--query', 'Optimize Hub login experience']);
  assert.equal(r.code, 0, r.out);
  assert.ok(!fs.existsSync(path.join(app, '.harness', 'tasks')));
  assert.equal(gitq(app, 'status', '--porcelain').trim(), '', 'context must not pollute git working tree');

  // 2. Native agent edits code, creates a design doc, AND commits before calling eval
  write(app, 'src/login.js', 'export const login = () => { console.log("oops"); return true; };\n');
  write(app, 'docs/design/login.md', '# Hub Login UX\n');
  gitq(app, 'add', '-A');
  gitq(app, 'commit', '-qm', 'feat: optimize login');

  // 3. Eval still catches console.log in the committed diff (using pre-work base_commit from anchor!)
  r = runCli(app, ['eval', '--strict']);
  assert.equal(r.code, 1, 'anchor base_commit must catch console.log even after mid-task commit');
  assert.match(r.out, /no-console: failed/);

  // 4. Fix and commit again; verify honest PROBES ONLY coverage vs `--check` upgrade, plus `--artifact`
  write(app, 'src/login.js', 'export const login = () => true;\n');
  gitq(app, 'add', '-A');
  gitq(app, 'commit', '-qm', 'fix: remove console.log');

  r = runCli(app, ['eval', '--artifact', 'docs/design/login.md', '--strict', '--markdown']);
  assert.equal(r.code, 0, r.out);
  assert.match(r.out, /PROBES ONLY \(no repo tests recorded\)/, 'probes-only run must report honest coverage');

  // Passing ad-hoc `--check` upgrades evidence to VERIFIED with real program check
  r = runCli(app, ['eval', '--check', 'login-test=node -e "process.exit(0)"', '--strict', '--markdown']);
  assert.equal(r.code, 0, r.out);
  assert.match(r.out, /### Nexum Delivery Evidence — ✅ VERIFIED/);
  assert.match(r.out, /\| `login-test` \| program \| ✅ passed \| ✅ current \|/);

  const taskIds = fs.readdirSync(path.join(app, '.harness', 'tasks'));
  assert.equal(taskIds.length, 1, 'anchor keeps retries in one task across commits');
  const inputYaml = fs.readFileSync(path.join(app, '.harness', 'tasks', taskIds[0], 'input.yaml'), 'utf8');
  const outputYaml = fs.readFileSync(path.join(app, '.harness', 'tasks', taskIds[0], 'output.yaml'), 'utf8');
  assert.match(inputYaml, /title: "?Optimize Hub login experience"?/, 'query from context becomes task title');
  assert.match(inputYaml, new RegExp(`base_commit: ${baseHead}`), 'pre-work base_commit preserved across commits');
  assert.match(outputYaml, /delivery_status: committed/, 'committed work is recorded as committed, not unchanged');
  assert.match(outputYaml, /docs\/design\/login\.md/, 'explicit --artifact is registered');
});

test('objective SDD detection (native vs superpowers) and pre-code --checkpoint avoid policy.approval_late', () => {
  const { backend } = setupProject();
  // Patch team policy to require approval: before_code and sdd: [superpowers]
  const root = path.dirname(backend);
  const eng = path.join(root, 'team-engineering');
  write(eng, 'policy.yaml', POLICY.replace('approval: none', 'approval: before_code\n      sdd: [superpowers]'));
  gitq(eng, 'add', '-A');
  gitq(eng, 'commit', '-qm', 'require approval before_code + superpowers');
  gitq(eng, 'tag', 'v4');
  write(backend, '.harness/config.yaml', 'version: 1\nengineering:\n  repository: ../team-engineering\n  ref: v4\nchecks:\n  unit-tests: "sh test/duplicate.sh"\n');
  gitq(backend, 'add', '-A');
  gitq(backend, 'commit', '-qm', 'use v4');

  // 0. Without Superpowers installed in host cache, merely writing docs/superpowers/ does NOT fake `superpowers`
  const emptyCodexHome = tmpdir('nexum-no-sp-');
  const noSpEnv = { CODEX_HOME: emptyCodexHome, CLAUDECODE: null };
  const fakeSpRoot = tmpdir('nexum-sp-imitate-');
  const fakeSpRepo = makeRepo(path.join(fakeSpRoot, 'app'), { files: { 'src/app.js': 'export const x = 1;\n' } });
  write(fakeSpRepo, 'docs/superpowers/specs/2026-12-13-fake.md', '# Imitated doc\n');
  let rFake = runCli(fakeSpRepo, ['eval', '--markdown'], noSpEnv);
  assert.equal(rFake.code, 0, rFake.out);
  assert.match(rFake.out, /\*\*SDD\*\*: `native`/, 'absent host superpowers plugin must not auto-claim superpowers');

  // 1. With Superpowers installed in host cache: pre-code design doc + checkpoint approval BEFORE code changes
  const spCodexHome = tmpdir('nexum-has-sp-');
  fs.mkdirSync(path.join(spCodexHome, 'plugins/cache/market/superpowers/7.0.2/.codex-plugin'), { recursive: true });
  fs.writeFileSync(path.join(spCodexHome, 'plugins/cache/market/superpowers/7.0.2/.codex-plugin/plugin.json'), '{"name":"superpowers","version":"7.0.2"}');
  const spEnv = { CODEX_HOME: spCodexHome, CLAUDECODE: null };
  write(backend, 'docs/superpowers/specs/2026-12-13-callback-design.md', '# Callback Design\n');
  let r = runCli(backend, ['eval', '--checkpoint', '--approved-by', 'alice'], spEnv);
  assert.equal(r.code, 0, r.out);
  assert.match(r.out, /Nexum Checkpoint recorded/);

  // 2. Now implement code and run final eval -> auto-detected superpowers, zero approval_late, zero sdd_mismatch!
  write(backend, 'src/payments/callback.js', FIXED_CALLBACK);
  r = runCli(backend, ['eval', '--review', 'passed', '--note', 'verified', '--strict', '--markdown'], spEnv);
  assert.equal(r.code, 0, r.out);
  assert.match(r.out, /\*\*SDD\*\*: `superpowers`/);
  assert.match(r.out, /`policy: payments` ✅ MET/);
  const taskId = fs.readdirSync(path.join(backend, '.harness', 'tasks'))[0];
  const chk = ok(backend, 'check', { task_id: taskId });
  const codes = chk.tasks[0].findings.map((f) => f.code);
  assert.ok(!codes.includes('policy.approval_late'), `checkpoint approval must not be late, got ${codes}`);
  assert.ok(!codes.includes('policy.sdd_mismatch'), `superpowers artifacts must match policy, got ${codes}`);
});

test('nexum context --mode lite|full checks host Superpowers installation and propagates user override through anchor to eval', () => {
  const { backend } = setupProject();
  const root = path.dirname(backend);
  const eng = path.join(root, 'team-engineering');
  write(eng, 'policy.yaml', POLICY.replace('approval: none', 'approval: none\n      sdd: [superpowers]'));
  gitq(eng, 'add', '-A');
  gitq(eng, 'commit', '-qm', 'require superpowers on payments');
  gitq(eng, 'tag', 'v5');
  write(backend, '.harness/config.yaml', 'version: 1\nengineering:\n  repository: ../team-engineering\n  ref: v5\nchecks:\n  unit-tests: "sh test/duplicate.sh"\n');
  gitq(backend, 'add', '-A');
  gitq(backend, 'commit', '-qm', 'use v5');

  const emptyCodex = tmpdir('nexum-mode-nosp-');
  const noSpEnv = { CODEX_HOME: emptyCodex, CLAUDECODE: null };

  // 1. `--mode full` without Superpowers installed warns clearly and reports installed: false
  let r = runCli(backend, ['context', '--mode', 'full', '--paths', 'src/readme-helper.js', '--query', 'UX polish'], noSpEnv);
  assert.equal(r.code, 0, r.out);
  assert.match(r.out, /Method \(user-selected\): superpowers \[user-override\]/);
  assert.match(r.out, /Status: NOT installed in host plugin cache/);

  // 2. `--mode lite` on a high-risk payment path records user override (`selected_by: user`) and prints policy note
  r = runCli(backend, ['context', '--mode', 'lite', '--paths', 'src/payments/callback.js', '--query', 'Quick callback fix'], noSpEnv);
  assert.equal(r.code, 0, r.out);
  assert.match(r.out, /Method \(user-selected\): native \[user-override\]/);
  assert.match(r.out, /do NOT invoke Superpowers/);
  assert.match(r.out, /recommends `superpowers`; recorded as user override/);

  // 3. Running `nexum eval` (without --sdd) inherits `native` + `selected_by: user` from the anchor!
  write(backend, 'src/payments/callback.js', FIXED_CALLBACK);
  r = runCli(backend, ['eval', '--review', 'passed', '--note', 'quick review'], noSpEnv);
  assert.equal(r.code, 0, r.out);
  const taskId = fs.readdirSync(path.join(backend, '.harness', 'tasks'))[0];
  const inputYaml = fs.readFileSync(path.join(backend, '.harness', 'tasks', taskId, 'input.yaml'), 'utf8');
  assert.match(inputYaml, /name: native/);
  assert.match(inputYaml, /selected_by: user/);

  // 4. With Superpowers installed, `--mode full` reports installed: true and version
  const spCodex = tmpdir('nexum-mode-sp-');
  fs.mkdirSync(path.join(spCodex, 'plugins/cache/market/superpowers/7.0.2/.codex-plugin'), { recursive: true });
  fs.writeFileSync(path.join(spCodex, 'plugins/cache/market/superpowers/7.0.2/.codex-plugin/plugin.json'), '{"name":"superpowers","version":"7.0.2"}');
  const spEnv = { CODEX_HOME: spCodex, CLAUDECODE: null };
  r = runCli(backend, ['context', '--mode', 'full', '--paths', 'src/readme-helper.js', '--json'], spEnv);
  assert.equal(r.code, 0, r.out);
  const parsed = JSON.parse(r.stdout);
  assert.equal(parsed.result.suggested_method.name, 'superpowers');
  assert.equal(parsed.result.suggested_method.selected_by, 'user');
  assert.equal(parsed.result.suggested_method.installed, true);
  assert.equal(parsed.result.suggested_method.version, '7.0.2');
});

test('nexum init configures Claude Code hooks and AGENTS.md idempotently without clobbering existing settings', () => {
  const root = tmpdir('nexum-init-test-');
  const app = makeRepo(path.join(root, 'app'));
  write(app, '.claude/settings.json', JSON.stringify({ model: 'opus', hooks: { SessionStart: [{ hooks: [{ type: 'command', command: 'echo custom' }] }] } }, null, 2));
  write(app, 'AGENTS.md', '# Existing Repo Rules\n\nKeep code clean.\n');

  // Dry run writes nothing
  let r = runCli(app, ['init', '--dry-run', '--json']);
  assert.equal(r.code, 0, r.out);
  const dry = JSON.parse(r.stdout);
  assert.equal(dry.result.dry_run, true);
  assert.deepEqual(dry.result.changes.map((c) => [c.target, c.action]), [['claude', 'update'], ['codex', 'update']]);
  assert.doesNotMatch(fs.readFileSync(path.join(app, 'AGENTS.md'), 'utf8'), /nexum-spec:start/);

  // Real init merges cleanly while preserving user's existing settings and hooks
  r = runCli(app, ['init', '--all']);
  assert.equal(r.code, 0, r.out);
  const settings = JSON.parse(fs.readFileSync(path.join(app, '.claude/settings.json'), 'utf8'));
  assert.equal(settings.model, 'opus', 'existing settings must be preserved');
  assert.equal(settings.hooks.SessionStart.length, 2, 'existing SessionStart hook preserved alongside nexum hook');
  assert.equal(settings.hooks.PreToolUse.length, 1);
  assert.equal(settings.hooks.Stop.length, 1);
  const agents = fs.readFileSync(path.join(app, 'AGENTS.md'), 'utf8');
  assert.match(agents, /# Existing Repo Rules/);
  assert.match(agents, /<!-- nexum-spec:start -->/);

  // Re-running init is completely idempotent (`keep` on both, zero duplicates)
  r = runCli(app, ['init', '--all', '--json']);
  assert.equal(r.code, 0, r.out);
  const second = JSON.parse(r.stdout);
  assert.deepEqual(second.result.changes.map((c) => c.action), ['keep', 'keep']);
  const settings2 = JSON.parse(fs.readFileSync(path.join(app, '.claude/settings.json'), 'utf8'));
  assert.equal(settings2.hooks.SessionStart.length, 2, 'must not duplicate hooks');
});

test('nexum eval switches SDD cleanly via resume on task reuse and evaluates require.review in policy status', () => {
  const { backend } = setupProject();

  // 1. Pre-code checkpoint in native mode
  write(backend, '.harness/specs/checkout.md', '# Checkout Design\n\nIdempotent payment.\n');
  let r = runCli(backend, ['eval', '--checkpoint', '--approved-by', 'alice', '--sdd', 'native', '--by', 'user', '--json']);
  assert.equal(r.code, 0, r.out);
  const cp = JSON.parse(r.stdout);
  assert.ok(cp.result.task_id);

  // 2. Fix payment callback & re-run eval switching explicitly to --sdd superpowers (must succeed via resume!)
  write(backend, 'src/payments/callback.js', FIXED_CALLBACK);
  r = runCli(backend, ['eval', '--sdd', 'superpowers', '--by', 'user', '--json']);
  assert.equal(r.code, 0, r.out);
  const afterSwitch = JSON.parse(r.stdout);
  assert.equal(afterSwitch.result.output.sdd.name, 'superpowers');
  const payPolicyBefore = afterSwitch.result.output.policy.find((p) => p.rule === 'payments');
  assert.ok(payPolicyBefore, 'expected payments policy match');
  assert.equal(payPolicyBefore.review, 'independent');
  assert.equal(payPolicyBefore.status, 'open', 'policy.status must remain open until independent review is recorded');

  // 3. Record independent review -> policy.status transitions to met
  r = runCli(backend, ['eval', '--review', 'passed', '--note', 'verified idempotency', '--json']);
  assert.equal(r.code, 0, r.out);
  const afterReview = JSON.parse(r.stdout);
  const payPolicyAfter = afterReview.result.output.policy.find((p) => p.rule === 'payments');
  assert.equal(payPolicyAfter.status, 'met', 'policy.status must become met once independent review passes');
});
