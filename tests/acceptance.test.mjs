// Acceptance criteria of the first public release (design section 10), driven through the CLI.
import test from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';
import {
  tmpdir, write, read, gitq, ok, nexum, events, runFiles, makeRepo, makeEngineering, head, validateWith,
  BACKEND_FILES, FIXED_CALLBACK,
} from './helpers.mjs';

function backendWithEngineering(root, { ref = 'v1' } = {}) {
  const eng = makeEngineering(path.join(root, 'team-engineering'));
  const backend = makeRepo(path.join(root, 'backend'), { files: BACKEND_FILES, remote: 'git@github.com:example/backend.git' });
  write(backend, '.harness/config.yaml', `version: 1\nengineering:\n  repository: ../team-engineering\n  ref: ${ref}\n`);
  gitq(backend, 'add', '-A');
  gitq(backend, 'commit', '-qm', 'connect team engineering');
  return { eng, backend };
}

function runCase(backend, sdd, { host = 'codex' } = {}) {
  const p = ok(backend, 'prepare', {
    requirement: { title: '充值回调幂等改造', external_id: 'REQ-142' },
    sdd,
    planned_paths: [{ path: 'src/payments/callback.js' }],
    host: { name: host },
  });
  write(backend, `${p.artifacts_dir}/spec.md`, `# 充值回调幂等改造 (${sdd.name})\n\n## Acceptance criteria\n- AC-01: WHEN the same callback arrives twice THE SYSTEM SHALL book it once\n`);
  ok(backend, 'register', { task_id: p.task_id, artifacts: [{ repo_id: 'backend', path: `${p.artifacts_dir}/spec.md`, title: `Spec (${sdd.name})` }] });
  return p;
}

test('Lite, then a custom SDD: both tasks use the same team rules version; Git traces each one\'s artifacts and evidence', () => {
  const root = tmpdir();
  const { eng, backend } = backendWithEngineering(root);
  const d = ok(backend, 'discover');
  assert.equal(d.engineering.commit, head(eng));
  assert.deepEqual(d.sdd.map((s) => s.name).sort(), ['careful', 'lite']);

  // Lite: the duplicate-callback check fails first, then passes after the fix
  const lite = runCase(backend, { source: 'engineering', name: 'lite', selected_by: 'agent', reason: 'default SDD' });
  assert.ok(lite.assets.policy_hints.some((h) => h.rule === 'payments' && /approval/.test(h.message)), 'policy hint for payment paths');
  assert.match(fs.readFileSync(lite.assets.sdd.entry_path, 'utf8'), /^name: lite$/m);
  let v = ok(backend, 'verify', { task_id: lite.task_id, checks: [{ id: 'duplicate-callback', repo_id: 'backend', command: 'sh test/duplicate.sh' }] });
  assert.equal(v.status, 'failed');
  write(backend, 'src/payments/callback.js', FIXED_CALLBACK);
  v = ok(backend, 'verify', { task_id: lite.task_id, checks: [{ id: 'duplicate-callback', repo_id: 'backend', command: 'sh test/duplicate.sh' }] });
  assert.equal(v.status, 'passed');
  const litOut = ok(backend, 'finalize', { task_id: lite.task_id }).output;
  assert.equal(litOut.verification.status, 'passed');
  assert.equal(litOut.verification.checks[0].id, 'duplicate-callback');

  // Custom SDD on the same assets
  const careful = runCase(backend, { source: 'engineering', name: 'careful', selected_by: 'user', reason: 'payment change: the team prefers careful' });
  ok(backend, 'record', { task_id: careful.task_id, type: 'approval.recorded', data: { decision: 'approved', by: 'alice' } });
  ok(backend, 'verify', { task_id: careful.task_id, checks: [{ id: 'duplicate-callback', repo_id: 'backend', command: 'sh test/duplicate.sh' }, { id: 'payment-review', repo_id: 'backend', agent: { result: 'passed', note: 'reviewed with payment-review' } }] });
  const carOut = ok(backend, 'finalize', { task_id: careful.task_id }).output;

  const litIn = lite.input; const carIn = careful.input;
  assert.equal(litIn.engineering.commit, head(eng));
  assert.equal(carIn.engineering.commit, litIn.engineering.commit, 'same team rules version');
  assert.equal(litIn.sdd.name, 'lite');
  assert.equal(carIn.sdd.name, 'careful');
  assert.equal(carIn.sdd.selected_by, 'user');
  assert.equal(carOut.approvals.length, 1);
  assert.equal(carOut.artifacts[0].title, 'Spec (careful)');
  assert.notEqual(carOut.artifacts[0].path, litOut.artifacts[0].path);
  for (const t of [lite.task_id, careful.task_id]) {
    const evs = events(backend, t);
    assert.ok(evs.some((e) => e.type === 'sdd.selected'));
    assert.ok(evs.some((e) => e.type === 'artifact.registered'));
    assert.ok(evs.some((e) => e.type === 'verification.completed' && e.data.result === 'passed'));
    assert.ok(evs.some((e) => e.type === 'assets.resolved' && e.data.engineering.commit === head(eng)));
  }
  // Everything is committable: the task data is ordinary files under .harness/tasks
  gitq(backend, 'add', '-A');
  gitq(backend, 'commit', '-qm', 'tasks');
  const tracked = gitq(backend, 'ls-files', '.harness').split('\n');
  assert.ok(tracked.some((f) => f.endsWith(`${lite.task_id}/output.yaml`)));
  assert.ok(!tracked.some((f) => f.includes('/local/')), 'local state is not committed');
  assert.equal(nexum(backend, 'check').code, 0);
});

test('two repositories: only the home repository is confirmed; project YAML has no repository list', () => {
  const root = tmpdir();
  const { backend } = backendWithEngineering(root);
  const frontend = makeRepo(path.join(root, 'frontend'), { files: { 'src/pay.vue': '<template/>\n' }, remote: 'https://user:secret@github.com/example/frontend.git' });
  const d = ok(backend, 'discover', { paths: [frontend] });
  assert.deepEqual(d.repositories.map((r) => r.id), ['backend', 'frontend']);
  assert.equal(d.repositories[1].remote, 'https://github.com/example/frontend.git', 'credentials removed');

  const req = { requirement: { title: '充值回调幂等改造' }, repositories: [{ path: backend }, { path: frontend }], sdd: { source: 'engineering', name: 'lite', selected_by: 'agent' } };
  const noHome = nexum(backend, 'prepare', req);
  assert.equal(noHome.code, 2);
  assert.match(noHome.error.message, /home repository/);

  const p = ok(backend, 'prepare', { ...req, home_repo: 'backend' });
  assert.equal(p.input.home_repo, 'backend');
  assert.deepEqual(p.input.repositories.map((r) => [r.id, r.path]), [['backend', '.'], ['frontend', '../frontend']]);
  assert.ok(fs.existsSync(path.join(backend, '.harness/tasks', p.task_id, 'input.yaml')));
  assert.ok(!fs.existsSync(path.join(frontend, '.harness')), 'participating repositories hold no task data');
  assert.equal(read(backend, '.harness/config.yaml'), 'version: 1\nengineering:\n  repository: ../team-engineering\n  ref: v1\n');
  assert.ok(!/frontend|home_repo|repositories/.test(read(backend, '.harness/config.yaml')));
  assert.ok(!JSON.stringify(events(backend, p.task_id)).includes('secret'), 'no credentials in events');

  // each repository delivers separately; the home repository collects
  write(frontend, 'src/pay.vue', '<template>paid</template>\n');
  ok(backend, 'verify', { task_id: p.task_id, checks: [{ id: 'frontend-tests', repo_id: 'frontend', command: 'exit 0' }] });
  const out = ok(backend, 'finalize', { task_id: p.task_id }).output;
  assert.deepEqual(out.repositories.map((r) => [r.id, r.delivery_status]), [['backend', 'unchanged'], ['frontend', 'uncommitted']]);
  assert.equal(out.verification.checks[0].repo_id, 'frontend');
});

test('the home repository merges first; the other repository\'s PR is backfilled later', () => {
  const root = tmpdir();
  const { backend } = backendWithEngineering(root);
  const frontend = makeRepo(path.join(root, 'frontend'), { remote: 'git@github.com:example/frontend.git' });
  gitq(backend, 'checkout', '-q', '-b', 'task/callback');
  const p = ok(backend, 'prepare', { requirement: { title: 'callback' }, home_repo: 'backend', repositories: [{ path: backend }, { path: frontend }], sdd: { source: 'engineering', name: 'lite', selected_by: 'agent' } });
  write(backend, 'src/payments/callback.js', FIXED_CALLBACK);
  ok(backend, 'verify', { task_id: p.task_id, checks: [{ id: 'duplicate-callback', repo_id: 'backend', command: 'sh test/duplicate.sh' }] });
  ok(backend, 'record', { task_id: p.task_id, type: 'delivery.updated', data: { repo_id: 'backend', status: 'pr_open', pr: 'https://github.com/example/backend/pull/142' } });
  ok(backend, 'record', { task_id: p.task_id, type: 'delivery.updated', data: { repo_id: 'frontend', status: 'pr_open', pr: 'https://github.com/example/frontend/pull/77' } });
  ok(backend, 'finalize', { task_id: p.task_id });
  gitq(backend, 'add', '-A');
  gitq(backend, 'commit', '-qm', 'callback idempotency + task data');
  // backend PR merges first
  gitq(backend, 'checkout', '-q', 'main');
  gitq(backend, 'merge', '-q', '--no-ff', '-m', 'merge #142', 'task/callback');
  const mergedTaskData = gitq(backend, 'ls-files', `.harness/tasks/${p.task_id}`);
  assert.match(mergedTaskData, /output\.yaml/);

  // later: frontend PR merges; backfill from a task-data-only branch of the home repository
  gitq(backend, 'checkout', '-q', '-b', 'task/callback-backfill');
  const r = ok(backend, 'resume', { task_id: p.task_id, reason: 'backfill', paths: [frontend], host: { name: 'claude-code' } });
  assert.equal(r.reason, 'backfill');
  ok(backend, 'record', { task_id: p.task_id, type: 'delivery.updated', data: { repo_id: 'backend', status: 'merged', pr: 'https://github.com/example/backend/pull/142', commit: head(backend) } });
  ok(backend, 'record', { task_id: p.task_id, type: 'delivery.updated', data: { repo_id: 'frontend', status: 'merged', pr: 'https://github.com/example/frontend/pull/77' } });
  const out = ok(backend, 'finalize', { task_id: p.task_id }).output;
  assert.deepEqual(out.repositories.map((x) => [x.id, x.delivery_status]), [['backend', 'merged'], ['frontend', 'merged']]);
  assert.equal(out.verification.status, 'passed', 'verification state is kept independently of delivery');
  assert.equal(out.runs.length, 2);
  const changed = gitq(backend, 'status', '--porcelain').split('\n').filter(Boolean);
  assert.ok(changed.length > 0 && changed.every((l) => l.includes('.harness/tasks/')), `backfill changes only task data: ${changed}`);
});

test('a deliberately failed verification, then resuming on the other host keeps both Runs', () => {
  const root = tmpdir();
  const { backend } = backendWithEngineering(root);
  const p = ok(backend, 'prepare', { requirement: { title: 'callback' }, sdd: { source: 'engineering', name: 'lite', selected_by: 'agent' }, host: { name: 'codex', session_id: 'codex-1' } });
  const v1 = ok(backend, 'verify', { task_id: p.task_id, checks: [{ id: 'duplicate-callback', repo_id: 'backend', command: 'sh test/duplicate.sh' }] });
  assert.equal(v1.status, 'failed');
  assert.match(v1.checks[0].output_tail, /booked twice/);
  // the Codex session ends without finalize (no run.finished)

  const r = ok(backend, 'resume', { task_id: p.task_id, host: { name: 'claude-code', session_id: 'cc-1' } });
  assert.equal(r.retry_of, p.run_id);
  assert.equal(r.reason, 'retry');
  assert.equal(r.runs[0].status, 'unknown');
  assert.equal(r.verification.status, 'failed', 'resume shows the earlier result');
  write(backend, 'src/payments/callback.js', FIXED_CALLBACK);
  ok(backend, 'verify', { task_id: p.task_id, checks: [{ id: 'duplicate-callback', repo_id: 'backend', command: 'sh test/duplicate.sh' }] });
  const out = ok(backend, 'finalize', { task_id: p.task_id }).output;

  assert.equal(runFiles(backend, p.task_id).length, 2, 'two Run files');
  assert.deepEqual(out.runs.map((x) => [x.host, x.status]), [['codex', 'unknown'], ['claude-code', 'finished']]);
  assert.equal(out.runs[1].retry_of, p.run_id);
  assert.equal(out.run_id, r.run_id);
  assert.equal(out.verification.status, 'passed');
  const results = events(backend, p.task_id).filter((e) => e.type === 'verification.completed').map((e) => [e.run_id, e.data.result]);
  assert.deepEqual(results, [[p.run_id, 'failed'], [r.run_id, 'passed']], 'both results are kept');
});

test('a legacy Harness task in the same repository is recognised and never rewritten', () => {
  const root = tmpdir();
  const backend = makeRepo(path.join(root, 'backend'));
  const legacyDir = path.join(backend, '.harness/tasks/T-42');
  write(legacyDir, 'manifest.json', JSON.stringify({ taskId: 'T-42', title: 'old task', verifyCmd: 'npm test' }, null, 2));
  write(legacyDir, 'requirement-snapshot.md', '# old\n');
  const before = fs.readdirSync(legacyDir).map((f) => [f, fs.readFileSync(path.join(legacyDir, f), 'utf8'), fs.statSync(path.join(legacyDir, f)).mtimeMs]);

  const d = ok(backend, 'discover');
  assert.deepEqual(d.tasks.map((t) => [t.task_id, t.format, t.read_only]), [['T-42', 'harness.legacy', true]]);
  for (const [cmd, req] of [
    ['resume', { task_id: 'T-42' }],
    ['register', { task_id: 'T-42', artifacts: [{ repo_id: 'backend', path: 'README.md', title: 'x' }] }],
    ['record', { task_id: 'T-42', type: 'observation.recorded', data: { note: 'x' } }],
    ['verify', { task_id: 'T-42', checks: [{ id: 'c', command: 'exit 0' }] }],
    ['finalize', { task_id: 'T-42', rebuild: true }],
  ]) {
    const r = nexum(backend, cmd, req);
    assert.equal(r.error.code, 'legacy_task', cmd);
    assert.equal(r.code, 4, cmd);
  }
  const c = ok(backend, 'check');
  assert.deepEqual(c.legacy.map((t) => t.task_id), ['T-42']);
  // a new task next to it works
  ok(backend, 'prepare', { requirement: { title: 'new' }, sdd: { source: 'builtin', name: 'lite', selected_by: 'agent' } });
  const after = fs.readdirSync(legacyDir).map((f) => [f, fs.readFileSync(path.join(legacyDir, f), 'utf8'), fs.statSync(path.join(legacyDir, f)).mtimeMs]);
  assert.deepEqual(after, before, 'legacy task untouched (content and mtime)');
  // a directory in neither format is reported, not guessed
  fs.mkdirSync(path.join(backend, '.harness/tasks/stray'));
  assert.deepEqual(ok(backend, 'check').invalid.map((t) => t.task_id), ['stray']);
});

test('D8: a changed source address or resolved commit stops resume until the user decides', () => {
  const root = tmpdir();
  const { eng, backend } = backendWithEngineering(root, { ref: 'main' });
  const p = ok(backend, 'prepare', { requirement: { title: 'callback' }, sdd: { source: 'engineering', name: 'lite', selected_by: 'agent' } });
  const c1 = head(eng);
  assert.equal(p.input.engineering.commit, c1);
  // unchanged source: resume continues without asking
  ok(backend, 'resume', { task_id: p.task_id });

  // the team publishes a new rules version on the tracked branch
  write(eng, 'rules/payment.md', read(eng, 'rules/payment.md') + '- Refunds are idempotent too.\n');
  gitq(eng, 'commit', '-qam', 'v2 rules');
  const c2 = head(eng);
  let r = nexum(backend, 'resume', { task_id: p.task_id });
  assert.equal(r.code, 3);
  assert.equal(r.error.code, 'confirmation_required');
  assert.equal(r.error.details.recorded.commit, c1);
  assert.equal(r.error.details.current.commit, c2);
  const runsBefore = runFiles(backend, p.task_id).length;
  assert.equal(runsBefore, 2, 'nothing written while waiting for the user');

  // keep: continue with the recorded commit
  const kept = ok(backend, 'resume', { task_id: p.task_id, confirm: { engineering: 'keep' } });
  assert.equal(kept.assets.engineering.commit, c1);
  assert.doesNotMatch(fs.readFileSync(path.join(kept.assets.root, 'rules/payment.md'), 'utf8'), /Refunds/);
  // update: a new Run records the new commit and the decision
  const upd = ok(backend, 'resume', { task_id: p.task_id, confirm: { engineering: 'update' } });
  assert.equal(upd.assets.engineering.commit, c2);
  const evs = events(backend, p.task_id);
  assert.deepEqual(evs.filter((e) => e.type === 'source.confirmed').map((e) => e.data.decision), ['keep', 'update']);
  assert.equal(read(backend, `.harness/tasks/${p.task_id}/input.yaml`).includes(c1), true, 'input.yaml keeps the initial commit');
  // after updating, the new commit is the record: no further question
  ok(backend, 'resume', { task_id: p.task_id });

  // a different repository address also stops
  const moved = path.join(root, 'team-engineering-moved');
  fs.cpSync(eng, moved, { recursive: true });
  write(backend, '.harness/config.yaml', 'version: 1\nengineering:\n  repository: ../team-engineering-moved\n  ref: main\n');
  r = nexum(backend, 'resume', { task_id: p.task_id });
  assert.equal(r.error.code, 'confirmation_required');
  assert.equal(r.error.details.repository_changed, true);

  // same repository, ref changed (v1 -> v2) also stops with ref_changed: true
  gitq(eng, 'tag', 'v2');
  write(backend, '.harness/config.yaml', 'version: 1\nengineering:\n  repository: ../team-engineering\n  ref: v1\n');
  const p2 = ok(backend, 'prepare', { requirement: { title: 'pinned-ref' }, sdd: { source: 'engineering', name: 'lite', selected_by: 'agent' } });
  assert.deepEqual(validateWith('input.schema.json', p2.input), []);
  assert.equal(p2.input.engineering.ref, 'v1');
  assert.equal(p2.input.engineering.commit, c1);
  write(backend, '.harness/config.yaml', 'version: 1\nengineering:\n  repository: ../team-engineering\n  ref: v2\n');
  r = nexum(backend, 'resume', { task_id: p2.task_id });
  assert.equal(r.code, 3);
  assert.equal(r.error.code, 'confirmation_required');
  assert.equal(r.error.details.ref_changed, true);
  assert.equal(r.error.details.current.ref, 'v2');
  assert.equal(r.error.details.current.commit, c2);
  const upd2 = ok(backend, 'resume', { task_id: p2.task_id, confirm: { engineering: 'update' } });
  assert.equal(upd2.assets.engineering.ref, 'v2');
  assert.equal(upd2.assets.engineering.commit, c2);
});

test('output.yaml is generated only by finalize and can be rebuilt from the events', () => {
  const root = tmpdir();
  const { backend } = backendWithEngineering(root);
  const p = ok(backend, 'prepare', { requirement: { title: 'callback' }, sdd: { source: 'engineering', name: 'lite', selected_by: 'agent' } });
  const outPath = path.join(backend, '.harness/tasks', p.task_id, 'output.yaml');
  write(backend, `${p.artifacts_dir}/spec.md`, '# spec\n');
  ok(backend, 'register', { task_id: p.task_id, artifacts: [{ repo_id: 'backend', path: `${p.artifacts_dir}/spec.md`, title: 'Spec' }] });
  ok(backend, 'verify', { task_id: p.task_id, checks: [{ id: 'unit', repo_id: 'backend', command: 'exit 0' }] });
  assert.ok(!fs.existsSync(outPath), 'not written during the process');
  const f = ok(backend, 'finalize', { task_id: p.task_id });
  assert.deepEqual(validateWith('output.schema.json', f.output), []);
  const original = fs.readFileSync(outPath, 'utf8');
  assert.match(original, /^kind: nexum\.task-output\nversion: 1\n/);

  fs.rmSync(outPath);
  ok(backend, 'finalize', { task_id: p.task_id, rebuild: true });
  assert.equal(fs.readFileSync(outPath, 'utf8'), original, 'rebuilt byte for byte');

  fs.writeFileSync(outPath, original.replace('passed', 'failed'));
  const c = ok(backend, 'check');
  assert.ok(c.tasks[0].findings.some((x) => x.code === 'output.stale'));
  ok(backend, 'finalize', { task_id: p.task_id, rebuild: true });
  assert.equal(fs.readFileSync(outPath, 'utf8'), original, 'events win over an edited output');
  assert.equal(runFiles(backend, p.task_id).length, 1, 'rebuild appends nothing');
});

test('the bundled Starter Pack routes payment changes to Superpowers from the host; Lite is flagged', () => {
  const root = tmpdir();
  const backend = makeRepo(path.join(root, 'backend'), { files: BACKEND_FILES, remote: 'git@github.com:example/backend.git' });
  const d = ok(backend, 'discover');
  assert.deepEqual(d.sdd.map((s) => s.name), ['lite']);
  assert.ok(d.sdd.every((s) => s.source === 'builtin'));

  const planned = [{ path: 'src/payments/callback.js' }];
  // discover suggests Superpowers before an SDD is chosen: not a bundled candidate, the host's entry
  const early = ok(backend, 'discover', { planned_paths: planned });
  assert.equal(early.policy_hints[0].rule, 'payments');
  const sug = early.sdd_suggestion;
  assert.equal(sug.name, 'superpowers');
  assert.equal(sug.source, 'third_party');
  assert.equal(sug.entry, 'superpowers:brainstorming');
  assert.match(sug.install, /claude-plugins-official/);
  assert.deepEqual(sug.rules, ['payments']);

  const lite = ok(backend, 'prepare', { requirement: { title: 'callback' }, sdd: { source: 'builtin', name: 'lite', selected_by: 'user', reason: 'Superpowers not installed' }, planned_paths: planned });
  assert.equal(lite.assets.policy_hints[0].sdd_mismatch, true);
  assert.match(lite.assets.policy_hints[0].message, /the team expects SDD superpowers.*lite is not one of them/);
  // the Lite template asks for the team rules
  assert.match(fs.readFileSync(path.join(path.dirname(lite.assets.sdd.entry_path), 'templates', 'spec.md'), 'utf8'), /## Team rules/);

  const sp = ok(backend, 'prepare', { requirement: { title: 'callback' }, sdd: { source: 'third_party', name: 'superpowers', entry: sug.entry, version: '7.0.2', selected_by: 'agent', reason: 'Policy payments' }, planned_paths: planned });
  assert.ok(!sp.assets.policy_hints[0].sdd_mismatch);
  assert.equal(sp.assets.sdd.host_entry, 'superpowers:brainstorming');
  const out = ok(backend, 'finalize', { task_id: sp.task_id }).output;
  assert.equal(out.policy[0].sdd, true);
});
