// The v1 protocol: envelope, exit codes, request validation, data integrity and privacy.
import test from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';
import { spawnSync } from 'node:child_process';
import { PLUGIN, ENV, tmpdir, write, read, gitq, ok, nexum, events, runFiles, makeRepo, validate, validateWith } from './helpers.mjs';

const BIN = path.resolve(process.env.NEXUM_SPEC_BIN || path.join(PLUGIN, 'bin', 'nexum'));
const raw = (cwd, args, input) => spawnSync(BIN, args, { cwd, encoding: 'utf8', env: ENV, input });
const NATIVE = { source: 'third_party', name: 'native', entry: 'host:native', selected_by: 'agent' };

test('handoff.sealed validates the envelope and sealed data', () => {
  const event = {
    version: 1, event_id: 'evt-001', task_id: 'task-001', run_id: 'run-001', seq: 1,
    type: 'handoff.sealed', timestamp: '2026-12-12T01:00:00Z', source: 'agent',
  };
  const data = {
    node_id: 'review', iteration: 1, artifact_contract: 'review@1',
    envelope_digest: 'sha256:' + 'a'.repeat(64), outcome: 'pass',
  };
  const file = path.join(PLUGIN, 'contracts/event.schema.json');
  const schema = JSON.parse(fs.readFileSync(file, 'utf8'));
  const commits = schema.$defs.handoff_sealed.properties.bound_commits;
  const check = (payload) => {
    const fullEvent = { ...event, data: payload };
    const errors = validateWith('event.schema.json', fullEvent);
    // The shared validator skips schema-valued additionalProperties.
    if (!errors.length && fullEvent.data.bound_commits) {
      for (const [repo, commit] of Object.entries(fullEvent.data.bound_commits)) {
        errors.push(...validate(commits.additionalProperties, commit, file, `$.data.bound_commits.${repo}`));
      }
    }
    return errors;
  };
  for (const outcome of ['pass', 'fail', 'paused_budget', 'waiting_gate']) {
    assert.deepEqual(check({ ...data, outcome }), []);
  }
  assert.deepEqual(check({ ...data, bound_commits: { repo: 'abc' } }), []);
  for (const key of Object.keys(data)) {
    const partial = { ...data };
    delete partial[key];
    assert.ok(check(partial).length > 0, key);
  }
  for (const patch of [
    { bound_commits: { repo: 42 } }, { bound_commits: { first: 'abc', second: null } },
    { node_id: 1 }, { iteration: 0 }, { iteration: 1.5 }, { artifact_contract: false },
    { envelope_digest: 'bad' }, { outcome: 'unknown' }, { bound_commits: [] }, { extra: true },
  ]) {
    assert.ok(check({ ...data, ...patch }).length > 0, JSON.stringify(patch));
  }
});

test('envelope, exit codes and request validation', () => {
  const dir = makeRepo(tmpdir());
  const v = ok(dir, 'version');
  assert.equal(v.protocol, 1);
  assert.equal(v.version, JSON.parse(fs.readFileSync(path.join(PLUGIN, 'package.json'), 'utf8')).version);
  for (const [args, code, err] of [
    [['bogus'], 2, 'usage'],
    [['version', '--json', '{nope'], 2, 'usage'],
    [['version', '--json', '[1]'], 2, 'usage'],
    [['version', '--json', '{"version":2}'], 2, 'usage'],
    [['version', '--json', '{"surprise":1}'], 2, 'usage'],
    [['version', '--flag'], 2, 'usage'],
    [['prepare', '--json', '{"requirement":{"title":"x"},"sdd":{"source":"builtin","name":"lite","selected_by":"agent","colour":"red"}}'], 2, 'usage'],
    [['prepare', '--json', '{"requirement":{"title":"x"},"sdd":{"source":"builtin","name":"nope","selected_by":"agent"}}'], 2, 'not_found'],
    [['resume', '--json', '{"task_id":"missing"}'], 2, 'not_found'],
    [['resume', '--json', '{"task_id":"../escape"}'], 2, 'usage'],
  ]) {
    const r = raw(dir, args);
    const res = JSON.parse(r.stdout);
    assert.deepEqual(validateWith('cli/envelope.schema.json', res), [], args.join(' '));
    assert.equal(res.ok, false, args.join(' '));
    assert.equal(res.error.code, err, args.join(' '));
    assert.equal(r.status, code, args.join(' '));
  }
  // request from a file and from stdin
  write(dir, 'req.json', JSON.stringify({ version: 1 }));
  assert.equal(JSON.parse(raw(dir, ['version', '--input', 'req.json']).stdout).ok, true);
  assert.equal(JSON.parse(raw(dir, ['version', '--input', '-'], '{"version":1}').stdout).ok, true);
  assert.equal(JSON.parse(raw(dir, ['help']).stdout).result.protocol, 1);
  // outside a git repository
  const plain = tmpdir();
  assert.equal(nexum(plain, 'prepare', { requirement: { title: 'x' }, sdd: NATIVE }).error.code, 'usage');
  assert.equal(nexum(plain, 'check').code, 2);
});

test('Run events are append-only with unique ids; writes are atomic and locked per task', () => {
  const dir = makeRepo(tmpdir());
  const p = ok(dir, 'prepare', { requirement: { title: 'x' }, sdd: NATIVE });
  const runFile = path.join(dir, '.harness/tasks', p.task_id, 'runs', `${p.run_id}.jsonl`);
  const before = fs.readFileSync(runFile, 'utf8');
  ok(dir, 'record', { task_id: p.task_id, type: 'observation.recorded', data: { note: 'scope agreed', kind: 'scope' } });
  const after = fs.readFileSync(runFile, 'utf8');
  assert.ok(after.startsWith(before), 'earlier lines unchanged');
  const r2 = ok(dir, 'resume', { task_id: p.task_id });
  const r3 = ok(dir, 'resume', { task_id: p.task_id });
  assert.equal(new Set([p.run_id, r2.run_id, r3.run_id]).size, 3);
  assert.equal(r3.retry_of, r2.run_id);
  const evs = events(dir, p.task_id);
  assert.equal(new Set(evs.map((e) => e.event_id)).size, evs.length, 'event ids unique');
  for (const run of [p.run_id, r2.run_id, r3.run_id]) {
    assert.deepEqual(evs.filter((e) => e.run_id === run).map((e) => e.seq), evs.filter((e) => e.run_id === run).map((_, i) => i + 1));
  }
  // only the latest Run is open; an older one cannot be written
  assert.equal(nexum(dir, 'record', { task_id: p.task_id, run_id: 'run-nope', type: 'observation.recorded', data: { note: 'x' } }).error.code, 'not_found');
  ok(dir, 'finalize', { task_id: p.task_id });
  assert.equal(nexum(dir, 'record', { task_id: p.task_id, type: 'observation.recorded', data: { note: 'x' } }).error.code, 'conflict');
  const taskDir = path.join(dir, '.harness/tasks', p.task_id);
  assert.deepEqual(fs.readdirSync(taskDir).filter((f) => f.includes('.tmp')), [], 'no temporary files left');

  // a live writer holds the lock
  const lockDir = path.join(dir, '.harness/local/locks');
  fs.writeFileSync(path.join(lockDir, `${p.task_id}.lock`), `${process.pid} now\n`);
  const locked = nexum(dir, 'resume', { task_id: p.task_id });
  assert.equal(locked.error.code, 'locked');
  assert.equal(locked.code, 4);
  // a lock left by a dead process is taken over
  fs.writeFileSync(path.join(lockDir, `${p.task_id}.lock`), '999999 then\n');
  ok(dir, 'resume', { task_id: p.task_id });
  assert.ok(!fs.existsSync(path.join(lockDir, `${p.task_id}.lock`)), 'lock released');
  assert.equal(read(dir, '.harness/.gitignore'), '/local/\n');
});

test('privacy: no command output, source or credentials in committed task data', () => {
  const dir = makeRepo(tmpdir(), { remote: 'https://oauth2:ghp_TOPSECRET@github.com/example/app.git' });
  const p = ok(dir, 'prepare', { requirement: { title: 'x' }, sdd: NATIVE });
  const v = ok(dir, 'verify', { task_id: p.task_id, checks: [{ id: 'leaky', command: 'echo PRIVATE_OUTPUT_LINE; echo API_KEY=abc >&2; exit 0' }] });
  assert.match(v.checks[0].output_tail, /PRIVATE_OUTPUT_LINE/, 'the caller sees the output');
  assert.ok(fs.readFileSync(v.checks[0].log, 'utf8').includes('API_KEY'), 'kept in .harness/local/logs');
  assert.ok(v.checks[0].log.includes('/.harness/local/logs/'));
  ok(dir, 'finalize', { task_id: p.task_id });
  const committed = ['input.yaml', 'output.yaml', ...runFiles(dir, p.task_id).map((f) => `runs/${f}`)]
    .map((f) => read(dir, `.harness/tasks/${p.task_id}/${f}`)).join('\n');
  for (const secret of ['PRIVATE_OUTPUT_LINE', 'API_KEY', 'TOPSECRET', 'oauth2']) assert.ok(!committed.includes(secret), secret);
  assert.ok(committed.includes('https://github.com/example/app.git'));
  const ev = events(dir, p.task_id).find((e) => e.type === 'verification.completed');
  assert.match(ev.data.output_digest, /^sha256:/);
  assert.equal(ev.data.check_source, 'program');
});

test('check reports and never blocks; verification sources are kept apart', () => {
  const dir = makeRepo(tmpdir(), { files: { 'src/payments/pay.js': 'x\n' } });
  const p = ok(dir, 'prepare', { requirement: { title: 'pay' }, sdd: NATIVE, planned_paths: [{ path: 'src/payments/pay.js' }] });
  assert.equal(p.assets.policy_hints[0].rule, 'payments');
  write(dir, 'src/payments/pay.js', 'y\n');
  ok(dir, 'verify', {
    task_id: p.task_id,
    checks: [
      { id: 'ci-build', ci: { result: 'passed', url: 'https://ci.example/1' } },
      { id: 'manual-look', manual: { result: 'passed', by: 'alice', note: 'looked at the page' } },
      { id: 'agent-claim', agent: { result: 'passed', note: 'reviewed' } },
    ],
  });
  const c = nexum(dir, 'check');
  assert.equal(c.code, 0, 'findings do not change the exit code');
  const codes = c.result.tasks[0].findings.map((f) => f.code);
  assert.ok(codes.includes('policy.hint'));
  assert.ok(codes.includes('policy.check_missing'));
  assert.ok(codes.includes('policy.approval_missing'));
  assert.ok(codes.includes('runs.open'));
  const out = ok(dir, 'finalize', { task_id: p.task_id }).output;
  assert.deepEqual(out.verification.checks.map((x) => x.source), ['ci', 'manual', 'agent']);
  assert.equal(nexum(dir, 'verify', { task_id: p.task_id, checks: [{ id: 'x', command: 'true', agent: { result: 'passed' } }] }).code, 4, 'run is finished');
});

test('setup validates the source and writes only on request; discover lists task formats', () => {
  const root = tmpdir();
  const eng = path.join(root, 'eng');
  fs.cpSync(path.join(PLUGIN, 'starter-pack'), eng, { recursive: true });
  gitq(eng, 'init', '-q', '-b', 'main'); gitq(eng, 'add', '-A'); gitq(eng, 'commit', '-qm', 'v1'); gitq(eng, 'tag', 'v1.0.0');
  const app = makeRepo(path.join(root, 'app'));
  const dry = ok(app, 'setup', { engineering: { repository: '../eng', ref: 'v1.0.0' } });
  assert.equal(dry.written, false);
  assert.ok(!fs.existsSync(path.join(app, '.harness/config.yaml')));
  assert.deepEqual(dry.resolved.sdd.sort(), []);
  assert.equal(nexum(app, 'setup', { engineering: { repository: '../eng', ref: 'v9' } }).error.code, 'not_found');
  assert.equal(nexum(app, 'setup', { engineering: { repository: '../missing' } }).code, 1);
  const w = ok(app, 'setup', { engineering: { repository: '../eng', ref: 'v1.0.0' }, write: true });
  assert.equal(w.written, true);
  assert.equal(read(app, '.harness/config.yaml'), 'version: 1\nengineering:\n  repository: ../eng\n  ref: v1.0.0\n');
  assert.equal(ok(app, 'setup', { engineering: { repository: '../eng', ref: 'v1.0.0' } }).changes[0].action, 'keep');
  write(app, '.harness/config.yaml', 'version: 1\nrepositories: [a]\n');
  assert.equal(nexum(app, 'discover').result.engineering.configured, false);
  assert.match(nexum(app, 'prepare', { requirement: { title: 'x' }, sdd: NATIVE }).error.message, /unknown setting "repositories"/);
});

test('third-party and project SDDs are recorded with a verifiable version or unknown', () => {
  const dir = makeRepo(tmpdir(), { files: { 'docs/sdd/our-way.md': '# our way\n' } });
  const tp = ok(dir, 'prepare', { requirement: { title: 'a' }, sdd: { source: 'third_party', name: 'superpowers', entry: 'superpowers:brainstorming', selected_by: 'user', reason: 'user asked for Superpowers' } });
  assert.equal(tp.input.sdd.version, 'unknown');
  assert.equal(tp.assets.sdd.host_entry, 'superpowers:brainstorming');
  const tp2 = ok(dir, 'prepare', { requirement: { title: 'b' }, sdd: { source: 'third_party', name: 'superpowers', entry: 'superpowers:brainstorming', version: '5.0.7', selected_by: 'agent' } });
  assert.equal(tp2.input.sdd.version, '5.0.7');
  const pr = ok(dir, 'prepare', { requirement: { title: 'c' }, sdd: { source: 'project', name: 'our-way', entry: 'docs/sdd/our-way.md', selected_by: 'agent' } });
  assert.match(pr.input.sdd.version, /^[0-9a-f]{40}$/, 'committed project SDD: version is the commit');
  assert.equal(nexum(dir, 'prepare', { requirement: { title: 'd' }, sdd: { source: 'engineering', name: 'lite', selected_by: 'agent' } }).code, 2, 'no engineering source configured');
  // switching SDD opens a new Run with sdd.selected
  const sw = ok(dir, 'resume', { task_id: tp.task_id, sdd: { source: 'third_party', name: 'native', entry: 'host:native', selected_by: 'user', reason: 'too heavy' } });
  assert.equal(sw.sdd.name, 'native');
  const out = ok(dir, 'finalize', { task_id: tp.task_id }).output;
  assert.equal(out.sdd.name, 'native');
  assert.deepEqual(events(dir, tp.task_id).filter((e) => e.type === 'sdd.selected').map((e) => e.data.name), ['superpowers', 'native']);
});

test('hardening: symlink escape, option injection, policy validation, planned_paths repo check, clean errors', () => {
  const root = tmpdir();
  const outside = path.join(root, 'secret.txt');
  fs.writeFileSync(outside, 'TOP_SECRET\n');
  const dir = makeRepo(path.join(root, 'app'));
  fs.symlinkSync(outside, path.join(dir, 'escape.md'));
  const p = ok(dir, 'prepare', { requirement: { title: 'sec' }, sdd: NATIVE });
  // symlink outside repo is rejected
  const reg = nexum(dir, 'register', { task_id: p.task_id, artifacts: [{ repo_id: 'app', path: 'escape.md', title: 'Escape' }] });
  assert.equal(reg.code, 2);
  assert.match(reg.error.message, /outside the repository/);

  // git option injection in repository URL is rejected
  const inj = nexum(dir, 'setup', { engineering: { repository: '--upload-pack=evil' } });
  assert.equal(inj.code, 2);
  assert.equal(inj.error.code, 'usage');

  // unknown planned_paths repo_id fails before creating a task directory
  const badPlan = nexum(dir, 'prepare', {
    task_id: 'should-not-exist',
    requirement: { title: 'bad plan' },
    sdd: NATIVE,
    planned_paths: [{ repo_id: 'typo-repo', path: 'src/a.js' }],
  });
  assert.equal(badPlan.code, 2);
  assert.equal(badPlan.error.code, 'not_found');
  assert.ok(!fs.existsSync(path.join(dir, '.harness/tasks/should-not-exist')), 'no half-created task dir');

  // missing version / kind in input.yaml produces clean error messages (no "undefined")
  write(dir, '.harness/tasks/bad-no-ver/input.yaml', 'kind: nexum.task\n');
  write(dir, '.harness/tasks/bad-no-kind/input.yaml', 'version: 1\n');
  const chk = ok(dir, 'check');
  for (const inv of chk.invalid) {
    assert.ok(!inv.reason.includes('undefined'), `unexpected undefined in: ${inv.reason}`);
  }

  // malformed policy.yaml is rejected rather than silently returning 0 hints
  const badEng = path.join(root, 'bad-eng');
  fs.cpSync(path.join(PLUGIN, 'starter-pack'), badEng, { recursive: true });
  write(badEng, 'policy.yaml', 'kind: nexum.policy\nversion: 1\nrules:\n  - id: typo\n    when:\n      path: ["src/**"]\n    require:\n      approval: before_code\n');
  gitq(badEng, 'init', '-q', '-b', 'main'); gitq(badEng, 'add', '-A'); gitq(badEng, 'commit', '-qm', 'bad policy');
  ok(dir, 'setup', { engineering: { repository: '../bad-eng' }, write: true });
  const bp = nexum(dir, 'prepare', { requirement: { title: 'x' }, sdd: NATIVE });
  assert.equal(bp.code, 2);
  assert.equal(bp.error.code, 'invalid_task');
  assert.match(bp.error.message, /policy\.yaml/);
});

test('hardening: check multi-repo policy, rejected approval, orphan run, verify logs, ci.commit and timeout', () => {
  const root = tmpdir();
  const backend = makeRepo(path.join(root, 'backend'), { files: { 'src/payments/pay.js': 'a\n' }, remote: 'git@github.com:example/backend.git' });
  const frontend = makeRepo(path.join(root, 'frontend'), { files: { 'src/app.js': 'a\n' }, remote: 'git@github.com:example/frontend.git' });
  const p = ok(backend, 'prepare', {
    requirement: { title: 'multi-check' },
    home_repo: 'backend',
    repositories: [{ path: backend }, { path: frontend }],
    sdd: NATIVE,
  });
  write(backend, 'src/payments/pay.js', 'b\n');
  // passing duplicate-callback in frontend must NOT satisfy backend's policy requirement
  // and a rejected approval must NOT clear policy.approval_missing
  ok(backend, 'record', { task_id: p.task_id, type: 'approval.recorded', data: { decision: 'rejected', by: 'alice' } });
  const v1 = ok(backend, 'verify', {
    task_id: p.task_id,
    checks: [
      { id: 'duplicate-callback', repo_id: 'frontend', command: 'echo run1; exit 0' },
      { id: 'ci-check', repo_id: 'backend', ci: { result: 'passed', url: 'https://ci.example/9', commit: 'a'.repeat(40) } },
    ],
  });
  // second run of same check id writes a separate log file
  const v2 = ok(backend, 'verify', {
    task_id: p.task_id,
    checks: [{ id: 'duplicate-callback', repo_id: 'frontend', command: 'echo run2; exit 0' }],
  });
  assert.notEqual(v1.checks[0].log, v2.checks[0].log, 'separate log per verification event');
  assert.ok(fs.readFileSync(v1.checks[0].log, 'utf8').includes('run1'));
  assert.ok(fs.readFileSync(v2.checks[0].log, 'utf8').includes('run2'));
  const ciEv = events(backend, p.task_id).find((e) => e.type === 'verification.completed' && e.data.check_id === 'ci-check');
  assert.equal(ciEv.data.commit, 'a'.repeat(40), 'ci.commit preserved');

  // timeout terminates a command that spawns a background child process without hanging
  const t0 = Date.now();
  const vt = ok(backend, 'verify', {
    task_id: p.task_id,
    checks: [{ id: 'hang', repo_id: 'backend', command: 'sleep 30 & wait', timeout_s: 1 }],
  });
  assert.equal(vt.status, 'failed');
  assert.ok(Date.now() - t0 < 8000, 'timeout killed process group promptly');

  // orphan run file without run.started is caught by check
  write(backend, `.harness/tasks/${p.task_id}/runs/run-orphan.jsonl`, '{"version":1,"event_id":"evt-0193e7c4-22a0-7c19-83b2-cc37f6ed7111","task_id":"' + p.task_id + '","run_id":"run-orphan","seq":1,"type":"observation.recorded","timestamp":"2026-12-10T00:00:00Z","source":"agent","data":{"note":"orphan"}}\n');
  const c = ok(backend, 'check', { task_id: p.task_id, paths: [frontend] });
  const codes = c.tasks[0].findings.map((f) => f.code);
  assert.ok(codes.includes('policy.check_missing'), 'frontend pass does not satisfy backend policy');
  assert.ok(codes.includes('policy.approval_missing'), 'rejected approval does not satisfy approval requirement');
  assert.ok(codes.includes('events.start'), 'orphan run without run.started is reported');
});

test('hardening: multi-repo discover finds config in non-first repo and no-remote repo can rebind', () => {
  const root = tmpdir();
  const eng = path.join(root, 'eng');
  fs.cpSync(path.join(PLUGIN, 'starter-pack'), eng, { recursive: true });
  write(eng, 'sdd/custom/SKILL.md', '---\nname: custom\ndescription: Custom SDD for test\n---\n# Custom\n');
  gitq(eng, 'init', '-q', '-b', 'main'); gitq(eng, 'add', '-A'); gitq(eng, 'commit', '-qm', 'v1');

  const backend = makeRepo(path.join(root, 'backend'));
  const frontend = makeRepo(path.join(root, 'frontend'));
  ok(backend, 'setup', { engineering: { repository: '../eng' }, write: true });

  // discover from frontend (no config) with backend in paths finds backend's config & custom SDD
  const d = ok(frontend, 'discover', { paths: [backend] });
  assert.equal(d.engineering.configured, true);
  assert.ok(d.sdd.some((s) => s.name === 'custom'));

  // no-remote participating repo moved to a new path can be rebound via resume paths
  const p = ok(backend, 'prepare', {
    requirement: { title: 'rebind' },
    home_repo: 'backend',
    repositories: [{ path: backend }, { path: frontend }],
    sdd: { source: 'engineering', name: 'custom', selected_by: 'agent' },
  });
  const relocated = path.join(root, 'frontend-moved');
  fs.renameSync(frontend, relocated);
  const r = ok(backend, 'resume', { task_id: p.task_id, paths: [relocated] });
  const fe = r.repositories.find((x) => x.id === 'frontend');
  assert.equal(fe.matched, true, 'no-remote repo rebound via explicit path');
  assert.equal(fe.root, relocated);
});
