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

  // verify without arguments runs the registered required check; the failing run is expected
  r = task(backend, ['verify', '--expect', 'fail']);
  assert.match(r.out, /duplicate-callback: failed \(`sh test\/duplicate\.sh`\), as expected/);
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

test('a Policy that names Superpowers: start stops until the agent confirms the host has it; the version comes from the host', () => {
  const backend = setup(POLICY.replace('sdd: [careful]', 'sdd: [superpowers]'));
  const codexHome = tmpdir();
  fs.mkdirSync(path.join(codexHome, 'plugins/cache/market/superpowers/7.0.2/.codex-plugin'), { recursive: true });
  fs.writeFileSync(path.join(codexHome, 'plugins/cache/market/superpowers/7.0.2/.codex-plugin/plugin.json'), '{"name":"superpowers","version":"7.0.2"}');
  const env = { CODEX_HOME: codexHome, CLAUDECODE: null };
  let r = task(backend, ['start', 'callback', '--paths', 'src/payments/callback.js'], env);
  assert.equal(r.code, 3, r.out);
  assert.match(r.out, /expects superpowers.*--sdd superpowers.*plugin install superpowers/s);
  assert.ok(!fs.existsSync(path.join(backend, '.harness', 'tasks')), 'nothing created');

  r = task(backend, ['start', 'callback', '--paths', 'src/payments/callback.js', '--sdd', 'superpowers'], env);
  assert.equal(r.code, 0, r.out);
  assert.match(r.out, /Follow it: host skill superpowers:brainstorming/);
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

test('usage errors say what is missing', () => {
  const backend = setup();
  assert.match(task(backend, ['start']).out, /a title is required/);
  assert.match(task(backend, ['decide', 'yes', '--by', 'x']).out, /approved, changes_requested or rejected/);
  assert.match(task(backend, ['start', 'x', '--bogus']).out, /unknown option --bogus/);
  assert.equal(task(backend, ['help']).code, 0);
});
