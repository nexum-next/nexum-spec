// One-shot conversion of internal 0.1.0 tasks (.nexum/tasks) into .harness/tasks (D4).
import test from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';
import { tmpdir, write, read, ok, events, makeRepo, head } from './helpers.mjs';

function legacy010(dir, id, status, extra = {}) {
  const base = head(dir);
  write(dir, `.nexum/tasks/${id}/contract.json`, JSON.stringify({
    schema: 'nexum.task/v1',
    identity: { id, title: `Task ${id}`, revision: 1, created_at: '2026-12-08T10:00:00.000Z', source: { type: 'issue', ref: 'REQ-7' }, tool: 'nexum-spec@0.1.0' },
    profile: { id: 'strict', knobs: { approval: 'before_code', tests: 'tdd' } },
    approval: { required: true, records: [{ by: 'alice', at: '2026-12-08T11:00:00.000Z', spec_digest: 'sha256:' + 'a'.repeat(64), plan_digest: null, note: 'ok', kind: 'conversation' }] },
    lifecycle: { status, base_commit: base, history: [] },
    ...extra,
  }, null, 2));
  write(dir, `.nexum/tasks/${id}/spec.md`, `# ${id}\n## Goal (Goal)\ng\n`);
  write(dir, `.nexum/tasks/${id}/plan.md`, '- [x] step\n');
  write(dir, `.nexum/tasks/${id}/evidence.json`, JSON.stringify({ schema: 'nexum.evidence/v1', task: id, manual: {}, runs: [{ result: 'pass', candidate: { head: base, dirty: false, worktree_digest: 'sha256:' + 'b'.repeat(64), untracked: 0 }, commands: [{ id: 'test', run: 'npm test', exit_code: 0, signal: null, duration_ms: 12, output_tail: 'SECRET OUTPUT' }] }] }));
}

test('convert turns 0.1.0 tasks into new-format tasks once, without touching .nexum/', () => {
  const dir = makeRepo(tmpdir(), { remote: 'git@github.com:example/app.git' });
  legacy010(dir, '20261208-done-task', 'done');
  legacy010(dir, '20261208-open-task', 'implementing');
  write(dir, '.nexum/tasks/broken/contract.json', '{nope');
  const snapshot = () => fs.readdirSync(path.join(dir, '.nexum/tasks'), { recursive: true }).sort().map((f) => [f, fs.statSync(path.join(dir, '.nexum/tasks', f)).isFile() ? read(dir, `.nexum/tasks/${f}`) : '']);
  const before = snapshot();

  const dry = ok(dir, 'convert');
  assert.equal(dry.written, false);
  assert.equal(dry.converted.length, 2);
  assert.ok(!fs.existsSync(path.join(dir, '.harness/tasks')));

  const w = ok(dir, 'convert', { write: true });
  assert.equal(w.converted.length, 2);
  assert.equal(w.skipped.length, 1);
  assert.deepEqual(snapshot(), before, '.nexum/ left as it was');
  const done = w.converted.find((c) => c.from.endsWith('done-task'));
  const evs = events(dir, done.task_id);
  assert.deepEqual(evs.map((e) => e.type), ['run.started', 'task.converted', 'artifact.registered', 'artifact.registered', 'approval.recorded', 'verification.completed', 'run.finished']);
  assert.equal(evs.find((e) => e.type === 'approval.recorded').data.by, 'alice');
  assert.ok(!JSON.stringify(evs).includes('SECRET OUTPUT'));
  const input = read(dir, `.harness/tasks/${done.task_id}/input.yaml`);
  assert.match(input, /converted_from:\n  format: "nexum\.task\/v1 \(\.nexum, 0\.1\.0\)"\n  id: 20261208-done-task/);
  assert.match(read(dir, `.harness/tasks/${done.task_id}/output.yaml`), /execution_status: finished/);
  assert.ok(fs.existsSync(path.join(dir, `.harness/tasks/${done.task_id}/artifacts/spec.md`)));
  // the unfinished task is resumable
  const open = w.converted.find((c) => c.from.endsWith('open-task'));
  assert.equal(ok(dir, 'resume', { task_id: open.task_id }).reason, 'retry');
  // idempotent
  const again = ok(dir, 'convert', { write: true });
  assert.equal(again.converted.length, 0);
  assert.equal(again.skipped.filter((s) => /already converted/.test(s.reason)).length, 2);
  assert.equal(ok(dir, 'check').summary.errors, 0);
});
