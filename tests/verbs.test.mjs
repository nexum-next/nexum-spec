// The agent-facing verbs: `nexum task start | decide | verify | done`. Few calls, short text, and
// Core observes artifacts, required checks and delivery itself.
import test from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';
import { tmpdir, write, gitq, ok, events, task, makeRepo, makeEngineering, validateWith, BACKEND_FILES, FIXED_CALLBACK } from './helpers.mjs';

const POLICY = `kind: nexum.policy
version: 1
checks:
  - id: duplicate-callback
    command: sh test/duplicate.sh
rules:
  - id: payments
    when:
      paths: ["**/payments/**"]
    require:
      approval: before_code
      sdd: [careful]
      checks: [duplicate-callback, payment-review]
      review: independent
`;

function setup(policy = POLICY) {
  const root = tmpdir();
  const eng = makeEngineering(path.join(root, 'team-engineering'));
  write(eng, 'policy.yaml', policy);
  gitq(eng, 'add', '-A');
  gitq(eng, 'commit', '-qm', 'policy');
  gitq(eng, 'tag', 'v2');
  const backend = makeRepo(path.join(root, 'backend'), { files: BACKEND_FILES, remote: 'git@github.com:example/backend.git' });
  write(backend, '.harness/config.yaml', 'version: 1\nengineering:\n  repository: ../team-engineering\n  ref: v2\n');
  gitq(backend, 'add', '-A');
  gitq(backend, 'commit', '-qm', 'connect team engineering');
  return backend;
}
const taskId = (backend) => fs.readdirSync(path.join(backend, '.harness', 'tasks'))[0];

test('a whole task in four verbs: the Policy picks the SDD, artifacts and required checks are found by Core', () => {
  const backend = setup();
  let r = task(backend, ['start', 'callback idempotency', '--paths', 'src/payments/callback.js']);
  assert.equal(r.code, 0, r.out);
  assert.match(r.out, /SDD: careful \(agent: Policy payments expects it\)/);
  assert.match(r.out, /duplicate-callback \(registered; `nexum task verify` runs them\)/);
  assert.match(r.out, /payment-review \(record your result/);
  const id = taskId(backend);
  const sel = events(backend, id).find((e) => e.type === 'sdd.selected').data;
  assert.equal(sel.source, 'engineering');
  assert.equal(sel.selected_by, 'agent');

  // the spec in the artifacts directory is registered and bound by the decision
  write(backend, `.harness/tasks/${id}/artifacts/spec.md`, '# Callback idempotency\n\n## Team rules\n- rules/payment.md: AC-01\n');
  r = task(backend, ['decide', 'approved', '--by', 'alice']);
  assert.equal(r.code, 0, r.out);
  assert.match(r.out, /Registered: \.harness\/tasks\/.*\/artifacts\/spec\.md/);
  const approval = events(backend, id).find((e) => e.type === 'approval.recorded').data;
  assert.equal(approval.by, 'alice');
  assert.equal(approval.artifacts.length, 1);

  // verify without arguments runs the registered required check; the failing run is expected and still shows why it failed
  r = task(backend, ['verify', '--expect', 'fail']);
  assert.match(r.out, /duplicate-callback: failed \(`sh test\/duplicate\.sh`\), as expected/);
  assert.match(r.out, /duplicate-callback failed|duplicate/i);
  assert.match(r.out, /payment-review have no registered command/);
  write(backend, 'src/payments/callback.js', FIXED_CALLBACK);
  r = task(backend, ['verify']);
  assert.match(r.out, /duplicate-callback: passed/);
  r = task(backend, ['verify', '--id', 'payment-review', '--agent-result', 'passed', '--note', 'reviewer subagent']);
  assert.match(r.out, /payment-review: passed \(agent result\)/);

  // a later edit: done runs the required check again on the current code
  write(backend, 'src/payments/callback.js', FIXED_CALLBACK + '// tidy\n');
  r = task(backend, ['done']);
  assert.equal(r.code, 0, r.out);
  assert.match(r.out, /Final checks on the current code:\nduplicate-callback: passed/);
  assert.match(r.out, /Delivery: uncommitted on main/);
  assert.match(r.out, /Evidence: duplicate-callback passed \(program\); payment-review passed \(agent\)/);
  const ev = events(backend, id);
  assert.equal(ev.filter((e) => e.type === 'verification.completed' && e.data.check_id === 'duplicate-callback').length, 3);
  assert.deepEqual(ev.filter((e) => e.type === 'delivery.updated').map((e) => e.data.status), ['uncommitted']);
  const out = ok(backend, 'finalize', { task_id: id, rebuild: true });
  assert.deepEqual(validateWith('output.schema.json', out.output), []);

  // no open task left
  r = task(backend, ['verify']);
  assert.equal(r.code, 2);
  assert.match(r.out, /no open Nexum task/);
});

test('a Policy that names Superpowers: stops when absent, auto-selects with version when installed in host', () => {
  const backend = setup(POLICY.replace('sdd: [careful]', 'sdd: [superpowers]'));
  const emptyCodexHome = tmpdir();
  const emptyEnv = { CODEX_HOME: emptyCodexHome, CLAUDECODE: null };
  let r = task(backend, ['start', 'callback', '--paths', 'src/payments/callback.js'], emptyEnv);
  assert.equal(r.code, 3, r.out);
  assert.match(r.out, /expects superpowers.*not found in the host plugin cache.*plugin install superpowers/s);
  assert.ok(!fs.existsSync(path.join(backend, '.harness', 'tasks')), 'nothing created when absent');

  const codexHome = tmpdir();
  fs.mkdirSync(path.join(codexHome, 'plugins/cache/market/superpowers/7.0.2/.codex-plugin'), { recursive: true });
  fs.writeFileSync(path.join(codexHome, 'plugins/cache/market/superpowers/7.0.2/.codex-plugin/plugin.json'), '{"name":"superpowers","version":"7.0.2"}');
  const env = { CODEX_HOME: codexHome, CLAUDECODE: null };
  r = task(backend, ['start', 'callback', '--paths', 'src/payments/callback.js'], env);
  assert.equal(r.code, 0, r.out);
  assert.match(r.out, /Follow it: host skill superpowers:brainstorming/);
  assert.match(r.out, /Team skills:/);
  const id = taskId(backend);
  const sel = events(backend, id).find((e) => e.type === 'sdd.selected').data;
  assert.deepEqual([sel.source, sel.name, sel.entry, sel.version], ['third_party', 'superpowers', 'superpowers:brainstorming', '7.0.2']);

  // Superpowers' design doc is found where Superpowers writes it
  write(backend, 'docs/superpowers/specs/2026-12-12-callback-design.md', '# Callback design\n');
  r = task(backend, ['decide', 'approved', '--by', 'dev'], env);
  assert.match(r.out, /Registered: docs\/superpowers\/specs\/2026-12-12-callback-design\.md/);
  // unchanged artifacts are not registered again
  r = task(backend, ['decide', 'approved', '--by', 'dev'], env);
  assert.doesNotMatch(r.out, /Registered:/);
});

test('sandbox resilience: unwritable user cache falls back cleanly, broken engineering source surfaces error, and read-only .git keeps content_tree', () => {
  if (process.platform === 'win32') return;
  const backend = setup();
  const roCache = tmpdir('nexum-ro-cache-');
  fs.chmodSync(roCache, 0o555);
  try {
    const env = { NEXUM_SPEC_CACHE: null, XDG_CACHE_HOME: roCache, HOME: roCache };
    let r = task(backend, ['start', 'sandbox task', '--paths', 'src/payments/callback.js'], env);
    assert.equal(r.code, 0, r.out);
    const id = taskId(backend);

    // Make .git read-only (as in Codex workspace-write sandbox) and verify + done still record content_tree
    const gitDir = path.join(backend, '.git');
    const chmodTree = (dir, mode) => {
      for (const e of fs.readdirSync(dir, { withFileTypes: true })) {
        const p = path.join(dir, e.name);
        if (e.isDirectory()) chmodTree(p, mode);
        else fs.chmodSync(p, mode);
      }
      fs.chmodSync(dir, mode);
    };
    const restoreTree = (dir) => {
      fs.chmodSync(dir, 0o755);
      for (const e of fs.readdirSync(dir, { withFileTypes: true })) {
        const p = path.join(dir, e.name);
        if (e.isDirectory()) restoreTree(p);
        else fs.chmodSync(p, 0o644);
      }
    };
    write(backend, 'src/payments/callback.js', FIXED_CALLBACK);
    chmodTree(gitDir, 0o555);
    try {
      r = task(backend, ['verify', '--id', 'duplicate-callback'], env);
      assert.equal(r.code, 0, r.out);
      r = task(backend, ['done'], env);
      assert.equal(r.code, 0, r.out);
      const ev = events(backend, id);
      const ver = ev.filter((e) => e.type === 'verification.completed').pop();
      assert.ok(ver?.data?.candidate?.tree, 'verification should record content_tree even with read-only .git');
      // Tamper after done: check (even from an unsandboxed Harness run) must flag verification.stale
      write(backend, 'src/payments/callback.js', FIXED_CALLBACK + '\n// tampered\n');
      const chk = ok(backend, 'check', { task_id: id });
      const codes = chk.tasks[0].findings.map((f) => f.code);
      assert.ok(codes.includes('verification.stale'), `expected verification.stale, got ${codes}`);
    } finally {
      restoreTree(gitDir);
    }
  } finally {
    fs.chmodSync(roCache, 0o755);
  }

  // Broken engineering source surfaces the real error instead of `unknown SDD "lite"`
  const broken = setup();
  write(broken, '.harness/config.yaml', 'version: 1\nengineering:\n  repository: ../does-not-exist\n  ref: v1\n');
  const r = task(broken, ['start', 'broken eng', '--paths', 'src/payments/callback.js']);
  assert.notEqual(r.code, 0);
  assert.match(r.out, /cannot load team engineering assets/i);
  assert.doesNotMatch(r.out, /unknown SDD "lite"/);
});

test('usage errors say what is missing', () => {
  const backend = setup();
  assert.match(task(backend, ['start']).out, /a title is required/);
  assert.match(task(backend, ['decide', 'yes', '--by', 'x']).out, /approved, changes_requested or rejected/);
  assert.match(task(backend, ['start', 'x', '--bogus']).out, /unknown option --bogus/);
  assert.equal(task(backend, ['help']).code, 0);
});
