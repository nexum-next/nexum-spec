// Evidence that no longer describes the task: approvals given before later artifact changes or
// after code changes, verifications of code that changed since, and the source a status rests on.
import test from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';
import {
  tmpdir, write, gitq, ok, events, makeRepo, makeEngineering, head, validateWith, BACKEND_FILES, FIXED_CALLBACK,
} from './helpers.mjs';

const DUP = { id: 'duplicate-callback', repo_id: 'backend', command: 'sh test/duplicate.sh' };

function setup() {
  const root = tmpdir();
  makeEngineering(path.join(root, 'team-engineering'));
  const backend = makeRepo(path.join(root, 'backend'), { files: BACKEND_FILES, remote: 'git@github.com:example/backend.git' });
  write(backend, '.harness/config.yaml', 'version: 1\nengineering:\n  repository: ../team-engineering\n  ref: v1\n');
  gitq(backend, 'add', '-A');
  gitq(backend, 'commit', '-qm', 'connect team engineering');
  const p = ok(backend, 'prepare', {
    requirement: { title: 'callback idempotency' },
    sdd: { source: 'engineering', name: 'careful', selected_by: 'agent', reason: 'payment change' },
    planned_paths: [{ path: 'src/payments/callback.js' }],
  });
  const spec = `${p.artifacts_dir}/spec.md`;
  write(backend, spec, '# spec\n- AC-01 duplicate callback books once\n');
  ok(backend, 'register', { task_id: p.task_id, artifacts: [{ repo_id: 'backend', path: spec, title: 'Spec' }] });
  return { backend, task: p.task_id, spec };
}

const approve = (backend, task, by = 'alice') => ok(backend, 'record', { task_id: task, type: 'approval.recorded', data: { decision: 'approved', by } });
const findings = (backend, task) => ok(backend, 'check', { task_id: task }).tasks[0].findings;
const codes = (backend, task) => findings(backend, task).map((f) => f.code);
// the Starter Pack policy also expects payment-review; these tests are about duplicate-callback
const dupMissing = (backend, task) => findings(backend, task).some((f) => f.code === 'policy.check_missing' && f.message.includes('duplicate-callback'));
const finalize = (backend, task) => {
  const out = ok(backend, 'finalize', { task_id: task }).output;
  assert.deepEqual(validateWith('output.schema.json', out), []);
  return out;
};

test('an approval stops counting once the artifacts it covered change; a new decision supersedes it', () => {
  const { backend, task, spec } = setup();
  approve(backend, task);
  write(backend, 'src/payments/callback.js', FIXED_CALLBACK);
  ok(backend, 'verify', { task_id: task, checks: [DUP] });
  let out = finalize(backend, task);
  assert.equal(out.approvals[0].state, 'current');
  assert.equal(out.approvals[0].artifacts[0].path, spec);
  let c = codes(backend, task);
  assert.ok(!c.includes('approval.stale') && !c.includes('policy.approval_missing') && !c.includes('policy.approval_late'), c.join());

  // the spec changes on disk only: check notices it before anyone registers it again
  ok(backend, 'resume', { task_id: task });
  write(backend, spec, '# spec\n- AC-01 duplicate callback books once\n- AC-02 missing txId is rejected\n');
  assert.ok(codes(backend, task).includes('approval.stale'));

  // registered again: the approval no longer covers the current spec
  ok(backend, 'register', { task_id: task, artifacts: [{ repo_id: 'backend', path: spec, title: 'Spec' }] });
  out = finalize(backend, task);
  assert.equal(out.approvals[0].state, 'artifacts_changed');
  c = codes(backend, task);
  assert.ok(c.includes('approval.stale') && c.includes('policy.approval_missing'), c.join());

  // the user decides again on the new spec
  ok(backend, 'resume', { task_id: task });
  approve(backend, task, 'bob');
  out = finalize(backend, task);
  assert.deepEqual(out.approvals.map((a) => a.state), ['superseded', 'current']);
  c = codes(backend, task);
  assert.ok(!c.includes('approval.stale') && !c.includes('policy.approval_missing'), c.join());
  // bob approved after the code had changed, but alice approved before: given in time
  assert.ok(!c.includes('policy.approval_late'), c.join());
});

test('an approval recorded only after the covered code changed is reported as late', () => {
  const { backend, task } = setup();
  write(backend, 'src/payments/callback.js', FIXED_CALLBACK);
  approve(backend, task);
  const ev = events(backend, task).find((e) => e.type === 'approval.recorded');
  assert.deepEqual(ev.data.candidates.map((x) => [x.repo_id, x.changed_paths, x.changed_paths_truncated]), [['backend', ['src/payments/callback.js'], false]]);
  assert.match(ev.data.candidates[0].tree, /^[0-9a-f]{40}/);
  ok(backend, 'verify', { task_id: task, checks: [DUP] });
  finalize(backend, task);
  const c = codes(backend, task);
  assert.ok(c.includes('policy.approval_late'), c.join());
  assert.ok(!c.includes('policy.approval_missing'), 'the approval itself is current');
});

test('a passing check of code that changed since is not current: status partial until verified again', () => {
  const { backend, task } = setup();
  write(backend, 'src/payments/callback.js', FIXED_CALLBACK);
  ok(backend, 'verify', { task_id: task, checks: [DUP] });
  write(backend, 'src/payments/callback.js', `${FIXED_CALLBACK}// refactor after the check\n`);
  let out = finalize(backend, task);
  assert.equal(out.verification.checks[0].result, 'passed');
  assert.equal(out.verification.checks[0].current, false);
  assert.equal(out.verification.status, 'partial');
  let c = codes(backend, task);
  assert.ok(c.includes('verification.stale'), c.join());
  assert.ok(dupMissing(backend, task), 'the stale pass does not satisfy the policy');

  ok(backend, 'resume', { task_id: task });
  ok(backend, 'verify', { task_id: task, checks: [DUP] });
  out = finalize(backend, task);
  assert.equal(out.verification.checks[0].current, true);
  assert.equal(out.verification.status, 'passed');
  c = codes(backend, task);
  assert.ok(!c.includes('verification.stale'), c.join());
  assert.ok(!dupMissing(backend, task));
});

test('committing the verified code (and the task data) keeps the check current', () => {
  const { backend, task } = setup();
  write(backend, 'src/payments/callback.js', FIXED_CALLBACK);
  ok(backend, 'verify', { task_id: task, checks: [DUP] });
  gitq(backend, 'add', '-A');
  gitq(backend, 'commit', '-qm', 'fix callback');
  const out = finalize(backend, task);
  assert.equal(out.verification.checks[0].current, true);
  assert.equal(out.verification.status, 'passed');
  const obs = events(backend, task).filter((e) => e.type === 'repo.observed').pop();
  const ver = events(backend, task).find((e) => e.type === 'verification.completed');
  assert.notEqual(obs.data.head, ver.data.candidate.head, 'HEAD moved');
  assert.equal(obs.data.tree, ver.data.candidate.tree, 'content did not');
});

test('a CI result is bound to the commit CI built, not to the local working tree', () => {
  const { backend, task } = setup();
  const built = head(backend);
  write(backend, 'src/payments/callback.js', FIXED_CALLBACK); // not what CI built
  ok(backend, 'verify', { task_id: task, checks: [{ id: 'ci', repo_id: 'backend', ci: { result: 'passed', url: 'https://ci.example/1', commit: built } }] });
  let out = finalize(backend, task);
  assert.equal(out.verification.checks[0].current, false);

  ok(backend, 'resume', { task_id: task });
  ok(backend, 'verify', { task_id: task, checks: [{ id: 'ci', repo_id: 'backend', ci: { result: 'passed', url: 'https://ci.example/2', commit: 'unknown-commit' } }] });
  out = finalize(backend, task);
  assert.equal(out.verification.checks[0].current, null, 'unknown commit: no claim either way');
  assert.equal(out.verification.assurance, 'ci');
});

test('assurance names the weakest source a status rests on', () => {
  const { backend, task } = setup();
  let out = finalize(backend, task);
  assert.equal(out.verification.assurance, 'none');
  ok(backend, 'resume', { task_id: task });
  write(backend, 'src/payments/callback.js', FIXED_CALLBACK);
  ok(backend, 'verify', { task_id: task, checks: [DUP] });
  out = finalize(backend, task);
  assert.equal(out.verification.assurance, 'program');
  ok(backend, 'resume', { task_id: task });
  ok(backend, 'verify', { task_id: task, checks: [{ id: 'payment-review', repo_id: 'backend', agent: { result: 'passed', note: 'self review' } }] });
  out = finalize(backend, task);
  assert.equal(out.verification.status, 'passed');
  assert.equal(out.verification.assurance, 'agent');
});

test('an output.yaml written by an earlier Core is reported as an older format, not as stale', () => {
  const { backend, task } = setup();
  approve(backend, task);
  write(backend, 'src/payments/callback.js', FIXED_CALLBACK);
  ok(backend, 'verify', { task_id: task, checks: [DUP] });
  finalize(backend, task);
  const outPath = path.join(backend, '.harness/tasks', task, 'output.yaml');
  const current = fs.readFileSync(outPath, 'utf8');
  // the same document without the fields earlier builds did not write
  // the intermediate format: evidence state, but no Policy obligations yet
  const noPolicy = current.replace(/^policy:( \[\])?\n( {2}.*\n)*/m, '');
  assert.notEqual(noPolicy, current);
  fs.writeFileSync(outPath, noPolicy);
  assert.ok(codes(backend, task).includes('output.older_format'));
  const old = noPolicy
    .replace(/^ {2}assurance: .*\n/m, '')
    .replace(/^ {6}current: .*\n/m, '')
    .replace(/^ {4}state: .*\n/m, '')
    .replace(/^ {4}artifacts:\n( {6}.*\n)+/m, '');
  assert.notEqual(old, current);
  fs.writeFileSync(outPath, old);
  const c = codes(backend, task);
  assert.ok(c.includes('output.older_format') && !c.includes('output.stale'), c.join());
  fs.writeFileSync(outPath, old.replace('decision: approved', 'decision: rejected'));
  assert.ok(codes(backend, task).includes('output.stale'), 'a real difference is still stale');
});

test('check compares the evidence with the code as it is now, even after finalize', () => {
  const root = tmpdir();
  const backend = makeRepo(path.join(root, 'backend'), { files: BACKEND_FILES, remote: 'git@github.com:example/backend.git' });
  const p = ok(backend, 'prepare', { requirement: { title: 'callback' }, sdd: { source: 'third_party', name: 'superpowers', entry: 'superpowers:brainstorming', selected_by: 'agent' }, planned_paths: [{ path: 'src/payments/callback.js' }] });
  write(backend, 'src/payments/callback.js', FIXED_CALLBACK);
  ok(backend, 'verify', { task_id: p.task_id, checks: [{ id: 'duplicate-callback', repo_id: 'backend', command: 'sh test/duplicate.sh' }] });
  ok(backend, 'finalize', { task_id: p.task_id });
  const codes = () => ok(backend, 'check', { task_id: p.task_id }).tasks[0].findings.map((f) => f.code);
  assert.ok(!codes().includes('verification.stale'));

  // one changed line after finalize: no Core call records it, check still sees it
  write(backend, 'src/payments/callback.js', FIXED_CALLBACK + '// edited later\n');
  const after = ok(backend, 'check', { task_id: p.task_id }).tasks[0].findings;
  const stale = after.find((f) => f.code === 'verification.stale');
  assert.ok(stale, after.map((f) => f.code).join(','));
  assert.match(stale.message, /working tree differs/);
  assert.ok(after.some((f) => f.code === 'policy.check_missing' && /duplicate-callback/.test(f.message)));

  // restoring the code makes the evidence current again
  write(backend, 'src/payments/callback.js', FIXED_CALLBACK);
  assert.ok(!codes().includes('verification.stale'));
});
