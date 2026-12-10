import test from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';
import { makeRepo, nexum, newTask, write, read, LITE_SPEC, FULL_SPEC } from './helpers.mjs';

const contract = (root, id) => JSON.parse(read(root, `.nexum/tasks/${id}/contract.json`));

test('lite task: create → implement → verify → done', () => {
  const root = makeRepo();
  const id = newTask(root, '--title', 'Lite change', '--slug', 'lite', '--paths', 'src/app.js');
  const c = contract(root, id);
  assert.equal(c.profile.id, 'lite');
  assert.equal(c.approval.required, false);
  assert.ok(!fs.existsSync(path.join(root, `.nexum/tasks/${id}/plan.md`)));
  write(root, `.nexum/tasks/${id}/spec.md`, LITE_SPEC);
  assert.equal(nexum(root, 'status', id, 'implementing').code, 0);
  write(root, 'src/app.js', 'module.exports = 3;\n');
  const v = nexum(root, 'verify', id);
  assert.equal(v.code, 0, v.out + v.err);
  assert.equal(contract(root, id).lifecycle.status, 'verifying');
  assert.equal(nexum(root, 'status', id, 'done').code, 0);
  assert.equal(nexum(root, 'check').code, 0);
});

test('policy raises the profile at creation', () => {
  const root = makeRepo();
  const id = newTask(root, '--title', 'Pay', '--slug', 'pay', '--paths', 'src/payments/pay.js', '--profile', 'lite');
  const c = contract(root, id);
  assert.equal(c.profile.id, 'strict');
  assert.equal(c.profile.history[0].reason, 'policy floor');
  assert.equal(c.approval.required, true);
  for (const f of ['spec.md', 'plan.md', 'review.md']) assert.ok(fs.existsSync(path.join(root, `.nexum/tasks/${id}/${f}`)), f);
});

test('strict task: implementation blocked until approval; spec change invalidates approval', () => {
  const root = makeRepo();
  const id = newTask(root, '--title', 'Pay', '--slug', 'pay', '--paths', 'src/payments/pay.js');
  assert.equal(nexum(root, 'status', id, 'implementing').code, 3);
  assert.equal(nexum(root, 'approve', id, '--by', 'alice').code, 3, 'incomplete template cannot be approved');
  write(root, `.nexum/tasks/${id}/spec.md`, FULL_SPEC);
  write(root, `.nexum/tasks/${id}/plan.md`, '# Plan\n## Steps\n- [ ] S1 (AC-01): add key\n');
  assert.equal(nexum(root, 'approve', id).code, 2, 'approver name required');
  assert.equal(nexum(root, 'approve', id, '--by', 'alice').code, 0);
  assert.equal(contract(root, id).lifecycle.status, 'approved');
  // checkbox progress does not invalidate
  write(root, `.nexum/tasks/${id}/plan.md`, '# Plan\n## Steps\n- [x] S1 (AC-01): add key\n');
  assert.equal(nexum(root, 'status', id, 'implementing').code, 0);
  // rewording or adding plan steps is execution detail: approval stays valid
  write(root, `.nexum/tasks/${id}/plan.md`, '# Plan\n## Steps\n- [x] S1 (AC-01): add key\n- [ ] S2 (AC-01): log duplicates\n');
  assert.equal(nexum(root, 'tasks', '--json').json().tasks[0].approval, 'valid');
  // editing open questions does not invalidate; editing ACs does
  write(root, `.nexum/tasks/${id}/spec.md`, FULL_SPEC + '\n## 开放问题 (Open Questions)\n- none\n');
  assert.equal(nexum(root, 'tasks', '--json').json().tasks[0].approval, 'valid');
  write(root, `.nexum/tasks/${id}/spec.md`, FULL_SPEC.replace('ignore it', 'ignore it and log it'));
  assert.equal(nexum(root, 'tasks', '--json').json().tasks[0].approval, 'stale');
  const chk = nexum(root, 'check');
  assert.equal(chk.code, 1);
  assert.match(chk.out, /approval not valid while implementing/);
});

test('verify fails without review for strict and done is refused after code changes', () => {
  const root = makeRepo();
  const id = newTask(root, '--title', 'Pay', '--slug', 'pay', '--paths', 'src/payments/pay.js');
  write(root, `.nexum/tasks/${id}/spec.md`, FULL_SPEC);
  write(root, `.nexum/tasks/${id}/plan.md`, '# Plan\n- [ ] S1 (AC-01): x\n');
  nexum(root, 'approve', id, '--by', 'alice');
  nexum(root, 'status', id, 'implementing');
  write(root, 'src/payments/pay.js', 'module.exports = 4;\n');
  let v = nexum(root, 'verify', id);
  assert.equal(v.code, 1);
  assert.match(v.out, /independent review required/);
  write(root, `.nexum/tasks/${id}/review.md`, 'Verdict: pass\n');
  v = nexum(root, 'verify', id);
  assert.equal(v.code, 0, v.out);
  write(root, 'src/payments/pay.js', 'module.exports = 5;\n');
  const d = nexum(root, 'status', id, 'done');
  assert.equal(d.code, 3);
  assert.match(d.err, /candidate fingerprint differs/);
  assert.equal(nexum(root, 'verify', id).code, 0);
  assert.equal(nexum(root, 'status', id, 'done').code, 0);
});

test('candidate prints the same fingerprint as strict Verify without changing task state', () => {
  const root = makeRepo();
  const id = newTask(root, '--title', 'Pay', '--slug', 'pay', '--paths', 'src/payments/pay.js');
  const dir = `.nexum/tasks/${id}`;
  write(root, `${dir}/spec.md`, FULL_SPEC);
  write(root, `${dir}/plan.md`, '# Plan\n- [ ] S1 (AC-01): x\n');
  assert.equal(nexum(root, 'approve', id, '--by', 'alice').code, 0);
  assert.equal(nexum(root, 'status', id, 'implementing').code, 0);

  const clean = nexum(root, 'candidate', '--json').json();
  assert.equal(clean.dirty, false);
  write(root, 'src/payments/new.js', 'module.exports = 4;\n');
  const snapshot = nexum(root, 'candidate', '--json').json();
  assert.equal(snapshot.head, clean.head);
  assert.equal(snapshot.dirty, true);
  assert.equal(snapshot.untracked, 1);
  assert.notEqual(snapshot.worktree_digest, clean.worktree_digest);

  const reference = `${snapshot.head}+dirty ${snapshot.worktree_digest}`;
  assert.equal(nexum(root, 'candidate').out.trim(), reference);
  assert.equal(contract(root, id).lifecycle.status, 'implementing');
  assert.ok(!fs.existsSync(path.join(root, dir, 'evidence.json')));

  write(root, `${dir}/review.md`, `Verdict: pass\n- Candidate: ${reference}\n`);
  const v = nexum(root, 'verify', id);
  assert.equal(v.code, 0, v.out + v.err);
  assert.ok(v.out.includes(reference));
  const evidence = JSON.parse(read(root, `${dir}/evidence.json`));
  assert.deepEqual(evidence.runs[0].candidate, snapshot);
});

test('failing command and uncovered AC fail verification', () => {
  const root = makeRepo();
  write(root, 'ok.sh', 'exit 1\n');
  const id = newTask(root, '--title', 'x', '--slug', 'x', '--paths', 'src/app.js', '--override', 'tests=ac_traced');
  write(root, `.nexum/tasks/${id}/spec.md`, LITE_SPEC.replace('- AC-01: WHEN', '- AC-02: WHEN z THE SYSTEM SHALL w\n- AC-01: WHEN'));
  const v = nexum(root, 'verify', id, '--json');
  assert.equal(v.code, 1);
  const r = v.json();
  assert.ok(r.reasons.some((x) => /command test failed/.test(x)));
  assert.ok(r.reasons.some((x) => /AC-02 has no verification mapping/.test(x)));
  assert.equal(nexum(root, 'status', id, 'done').code, 3);
});

test('lite task that touches a policy path is caught on the real diff and can be raised in place', () => {
  const root = makeRepo();
  const id = newTask(root, '--title', 'x', '--slug', 'x', '--paths', 'src/app.js');
  write(root, `.nexum/tasks/${id}/spec.md`, LITE_SPEC);
  nexum(root, 'status', id, 'implementing');
  write(root, 'src/payments/pay.js', 'module.exports = 9;\n');
  const v = nexum(root, 'verify', id);
  assert.equal(v.code, 1);
  assert.match(v.out, /require at least strict/);
  assert.equal(nexum(root, 'check').code, 1);
  assert.equal(nexum(root, 'profile', id, 'strict').code, 2, 'reason required');
  const p = nexum(root, 'profile', id, 'strict', '--reason', 'touches payments');
  assert.equal(p.code, 0, p.err);
  const c = contract(root, id);
  assert.equal(c.profile.id, 'strict');
  assert.equal(c.lifecycle.status, 'draft');
  assert.equal(c.approval.required, true);
  const spec = read(root, `.nexum/tasks/${id}/spec.md`);
  assert.match(spec, /\(Design & Decisions\)/);
  assert.match(spec, /AC-01: WHEN x THE SYSTEM SHALL y/, 'existing content kept');
  assert.ok(fs.existsSync(path.join(root, `.nexum/tasks/${id}/plan.md`)));
  assert.equal(nexum(root, 'profile', id, 'lite', '--reason', 'x').code, 3, 'no downgrade');
});

test('manual verification is bound to the candidate', () => {
  const root = makeRepo();
  const id = newTask(root, '--title', 'x', '--slug', 'x', '--paths', 'src/app.js');
  write(root, `.nexum/tasks/${id}/spec.md`, LITE_SPEC.replace('- AC-01: cmd:test', '- AC-01: manual: open the page and look'));
  nexum(root, 'status', id, 'implementing');
  assert.equal(nexum(root, 'verify', id).code, 1);
  assert.equal(nexum(root, 'verify', id, '--manual', 'AC-01', '--note', 'looked fine', '--by', 'bob').code, 0);
  assert.equal(nexum(root, 'verify', id).code, 0);
  write(root, 'src/app.js', 'module.exports = 7;\n');
  const v = nexum(root, 'verify', id);
  assert.equal(v.code, 1);
  assert.match(v.out, /older candidate/);
});

test('blocked tasks resume no further than where they stopped', () => {
  const root = makeRepo();
  const id = newTask(root, '--title', 'x', '--slug', 'x', '--paths', 'src/app.js');
  assert.equal(nexum(root, 'status', id, 'blocked').code, 3, 'reason required');
  assert.equal(nexum(root, 'status', id, 'blocked', '--reason', 'waiting for API key').code, 0);
  assert.equal(nexum(root, 'status', id, 'verifying').code, 3);
  assert.equal(nexum(root, 'status', id, 'draft').code, 0);
  assert.equal(nexum(root, 'status', id, 'cancelled').code, 0);
  assert.equal(nexum(root, 'status', id, 'implementing').code, 3);
});

test('verify refuses commands that modify the working tree', () => {
  const root = makeRepo();
  write(root, 'ok.sh', 'echo x >> src/app.js\n');
  const id = newTask(root, '--title', 'x', '--slug', 'x', '--paths', 'src/app.js');
  write(root, `.nexum/tasks/${id}/spec.md`, LITE_SPEC);
  const v = nexum(root, 'verify', id);
  assert.equal(v.code, 1);
  assert.match(v.out, /working tree changed while verification was running/);
});
