// Policy as data the evidence can be compared with: the check registry, rules that start to match
// as the code changes, the SDD a rule expects, and per-rule obligations in output.yaml.
import test from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';
import {
  tmpdir, write, gitq, ok, nexum, events, makeRepo, makeEngineering, validateWith, BACKEND_FILES, FIXED_CALLBACK,
} from './helpers.mjs';

const POLICY = `kind: nexum.policy
version: 1
checks:
  - id: duplicate-callback
    command: sh test/duplicate.sh
    covers: [payments]
  - id: frontend-only
    command: exit 0
    repositories: ["*frontend*"]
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
  gitq(eng, 'commit', '-qm', 'policy with a check registry');
  gitq(eng, 'tag', 'v2');
  const backend = makeRepo(path.join(root, 'backend'), { files: BACKEND_FILES, remote: 'git@github.com:example/backend.git' });
  write(backend, '.harness/config.yaml', 'version: 1\nengineering:\n  repository: ../team-engineering\n  ref: v2\n');
  gitq(backend, 'add', '-A');
  gitq(backend, 'commit', '-qm', 'connect team engineering');
  return backend;
}

const sdd = (name) => (name === 'native'
  ? { source: 'third_party', name: 'native', entry: 'host:native', selected_by: 'agent', reason: 'test' }
  : { source: 'engineering', name, selected_by: 'agent', reason: 'test' });
const prepare = (backend, name, planned = [{ path: 'src/payments/callback.js' }]) =>
  nexum(backend, 'prepare', { requirement: { title: 'callback idempotency' }, sdd: sdd(name), ...(planned ? { planned_paths: planned } : {}) });
const findings = (backend, task) => ok(backend, 'check', { task_id: task }).tasks[0].findings;
const has = (backend, task, code, text = '') => findings(backend, task).some((f) => f.code === code && f.message.includes(text));

test('a check given by id runs the command the team registered; another command is recorded as the agent\'s', () => {
  const backend = setup();
  const p = prepare(backend, 'careful').result;
  let v = ok(backend, 'verify', { task_id: p.task_id, checks: [{ id: 'duplicate-callback', repo_id: 'backend' }] });
  assert.equal(v.checks[0].command, 'sh test/duplicate.sh');
  assert.equal(v.checks[0].command_source, 'registry');
  assert.equal(v.status, 'failed');
  write(backend, 'src/payments/callback.js', FIXED_CALLBACK);
  v = ok(backend, 'verify', { task_id: p.task_id, checks: [{ id: 'duplicate-callback', repo_id: 'backend' }] });
  assert.equal(v.status, 'passed');
  assert.ok(!has(backend, p.task_id, 'check.command_mismatch'));

  // the agent picks its own command for the same id
  ok(backend, 'verify', { task_id: p.task_id, checks: [{ id: 'duplicate-callback', repo_id: 'backend', command: 'true' }] });
  const ev = events(backend, p.task_id).filter((e) => e.type === 'verification.completed').pop();
  assert.equal(ev.data.command_source, 'agent');
  assert.ok(has(backend, p.task_id, 'check.command_mismatch', 'duplicate-callback'));

  // no registered command and none given: a usage error, nothing recorded
  const before = events(backend, p.task_id).length;
  const bad = nexum(backend, 'verify', { task_id: p.task_id, checks: [{ id: 'payment-review', repo_id: 'backend' }] });
  assert.equal(bad.error.code, 'usage');
  assert.match(bad.error.message, /registers no command/);
  // registered for other repositories only
  const other = nexum(backend, 'verify', { task_id: p.task_id, checks: [{ id: 'frontend-only', repo_id: 'backend' }] });
  assert.equal(other.error.code, 'usage');
  assert.match(other.error.message, /other repositories/);
  assert.equal(events(backend, p.task_id).length, before);
});

test('a rule that matches only once code changes is recorded and shown then, once', () => {
  const backend = setup();
  const r = prepare(backend, 'careful', null);
  assert.ok(r.res.warnings.some((w) => /no planned_paths/.test(w)), r.res.warnings.join('\n'));
  const task = r.result.task_id;
  assert.deepEqual(r.result.assets.policy_hints, []);
  assert.ok(!events(backend, task).some((e) => e.type === 'policy.matched'));

  write(backend, 'src/payments/callback.js', FIXED_CALLBACK);
  write(backend, `${r.result.artifacts_dir}/spec.md`, '# spec\n');
  const reg = nexum(backend, 'register', { task_id: task, artifacts: [{ repo_id: 'backend', path: `${r.result.artifacts_dir}/spec.md`, title: 'Spec' }] });
  assert.equal(reg.result.policy_hints[0].rule, 'payments');
  assert.ok(reg.res.warnings.some((w) => /new Policy match: policy payments/.test(w)));
  let matched = events(backend, task).filter((e) => e.type === 'policy.matched');
  assert.deepEqual(matched.map((e) => [e.data.rule, e.data.repo_id, e.data.trigger, e.data.paths]), [['payments', 'backend', 'changed', ['src/payments/callback.js']]]);

  const v = nexum(backend, 'verify', { task_id: task, checks: [{ id: 'duplicate-callback', repo_id: 'backend' }] });
  assert.deepEqual(v.result.policy_hints, []);
  matched = events(backend, task).filter((e) => e.type === 'policy.matched');
  assert.equal(matched.length, 1, 'recorded once');
});

test('planned paths record the match at prepare; output.yaml says which obligations are met', () => {
  const backend = setup();
  const p = prepare(backend, 'careful').result;
  assert.equal(p.assets.policy_hints[0].rule, 'payments');
  assert.ok(!p.assets.policy_hints[0].sdd_mismatch);
  const m = events(backend, p.task_id).find((e) => e.type === 'policy.matched');
  assert.equal(m.data.trigger, 'planned');

  write(backend, `${p.artifacts_dir}/spec.md`, '# spec\n');
  ok(backend, 'register', { task_id: p.task_id, artifacts: [{ repo_id: 'backend', path: `${p.artifacts_dir}/spec.md`, title: 'Spec' }] });
  let out = ok(backend, 'finalize', { task_id: p.task_id }).output;
  assert.deepEqual(validateWith('output.schema.json', out), []);
  assert.equal(out.policy.length, 1);
  assert.deepEqual(
    { ...out.policy[0], evidence_ref: undefined },
    {
      rule: 'payments', repo_id: 'backend', trigger: 'planned',
      checks: [{ id: 'duplicate-callback', passed: false }, { id: 'payment-review', passed: false }],
      approval: false, sdd: true, review: 'independent', status: 'open', evidence_ref: undefined,
    },
  );

  ok(backend, 'resume', { task_id: p.task_id });
  ok(backend, 'record', { task_id: p.task_id, type: 'approval.recorded', data: { decision: 'approved', by: 'alice' } });
  write(backend, 'src/payments/callback.js', FIXED_CALLBACK);
  ok(backend, 'verify', { task_id: p.task_id, checks: [
    { id: 'duplicate-callback', repo_id: 'backend' },
    { id: 'payment-review', repo_id: 'backend', agent: { result: 'passed', note: 'payment-review skill' } },
  ] });
  out = ok(backend, 'finalize', { task_id: p.task_id }).output;
  assert.deepEqual(out.policy[0].checks.map((c) => c.passed), [true, true]);
  assert.equal(out.policy[0].approval, true);
  assert.equal(out.policy[0].status, 'met');
  assert.ok(!has(backend, p.task_id, 'policy.check_missing') && !has(backend, p.task_id, 'policy.sdd_mismatch'));
});

test('an SDD the rule does not accept is noted in the hint, the output and check', () => {
  const backend = setup();
  const p = prepare(backend, 'native').result;
  const hint = p.assets.policy_hints[0];
  assert.equal(hint.sdd_mismatch, true);
  assert.match(hint.message, /the selected SDD native is not one of them/);
  write(backend, 'src/payments/callback.js', FIXED_CALLBACK);
  const out = ok(backend, 'finalize', { task_id: p.task_id }).output;
  assert.equal(out.policy[0].sdd, false);
  assert.equal(out.policy[0].status, 'open');
  assert.ok(has(backend, p.task_id, 'policy.sdd_mismatch', 'expects SDD careful; the task uses native'));

  // switching SDD on resume is reflected
  ok(backend, 'resume', { task_id: p.task_id, sdd: sdd('careful') });
  const again = ok(backend, 'finalize', { task_id: p.task_id }).output;
  assert.equal(again.policy[0].sdd, true);
  assert.ok(!has(backend, p.task_id, 'policy.sdd_mismatch'));
});

test('a malformed check registry is rejected with the reason', () => {
  const dup = POLICY.replace('  - id: frontend-only', '  - id: duplicate-callback');
  let r = prepare(setup(dup), 'native');
  assert.equal(r.error.code, 'invalid_task');
  assert.match(r.error.message, /defined twice/);
  r = prepare(setup(POLICY.replace('    command: exit 0\n', '')), 'native');
  assert.match(r.error.message, /checks\[1\]\.command is required/);
  r = prepare(setup(POLICY.replace('    covers: [payments]\n', '    runs: always\n')), 'native');
  assert.match(r.error.message, /unknown field "runs"/);
});

test('rules may require checks the registry does not define: prepare says so', () => {
  const backend = setup();
  const r = prepare(backend, 'careful');
  assert.ok(r.res.warnings.some((w) => /registry does not define: payment-review/.test(w)), r.res.warnings.join('\n'));
});

test('discover shows the rules that match the planned paths and the SDD they ask for', () => {
  const backend = setup();
  const bare = nexum(backend, 'discover');
  assert.deepEqual(bare.result.policy_hints, []);
  assert.equal(bare.result.sdd_suggestion, null);
  assert.ok(bare.res.warnings.some((w) => /pass planned_paths/.test(w)), bare.res.warnings.join('\n'));

  const d = nexum(backend, 'discover', { planned_paths: [{ path: 'src/payments/callback.js' }, { path: 'README.md' }] });
  assert.equal(d.result.policy_hints.length, 1);
  assert.deepEqual(d.result.policy_hints[0].paths, ['src/payments/callback.js']);
  assert.deepEqual(d.result.sdd_suggestion, { name: 'careful', rules: ['payments'] });
  assert.ok(!d.res.warnings.some((w) => /pass planned_paths/.test(w)));
  assert.ok(!fs.existsSync(path.join(backend, '.harness', 'tasks')), 'discover writes nothing');

  // paths that match no rule: nothing to suggest
  assert.equal(ok(backend, 'discover', { planned_paths: [{ path: 'README.md' }] }).sdd_suggestion, null);
  // an unknown repository is an error
  assert.equal(nexum(backend, 'discover', { planned_paths: [{ repo_id: 'nope', path: 'a' }] }).error.code, 'not_found');
});

test('discover says when the matched rules accept no common SDD', () => {
  const policy = POLICY + `  - id: audit
    when:
      paths: ["**/callback.js"]
    require:
      sdd: [lite]
`;
  const d = ok(setup(policy), 'discover', { planned_paths: [{ path: 'src/payments/callback.js' }] });
  assert.deepEqual(d.policy_hints.map((h) => h.rule), ['payments', 'audit']);
  assert.equal(d.sdd_suggestion.name, null);
  assert.deepEqual(d.sdd_suggestion.rules, ['payments', 'audit']);
  assert.match(d.sdd_suggestion.reason, /ask the user/);
});
