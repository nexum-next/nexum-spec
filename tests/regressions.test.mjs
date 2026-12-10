// Regressions found in the 0.1 release-readiness review (RELEASE-READINESS.md P1-1..P1-3).
import test from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';
import { makeRepo, nexum, newTask, write, read, tmpdir, LITE_SPEC } from './helpers.mjs';

const REVIEW_SPEC = LITE_SPEC.replace('- AC-01: cmd:test', '- AC-01: review');

test('P1-1: a `review` mapping is covered by self-review when review=self', () => {
  const root = makeRepo();
  const id = newTask(root, '--title', 'Lite review', '--slug', 'lite-review', '--paths', 'src/app.js');
  write(root, `.nexum/tasks/${id}/spec.md`, REVIEW_SPEC);
  nexum(root, 'status', id, 'implementing');
  write(root, 'src/app.js', 'module.exports = 4;\n');
  const v = nexum(root, 'verify', id, '--json');
  assert.equal(v.code, 0, v.out + v.err);
  const run = v.json();
  assert.equal(run.result, 'pass');
  assert.match(run.warnings.join('\n'), /AC-01 is covered only by the agent's self-review/);

  // a review.md that says fail still fails, even under review=self
  write(root, `.nexum/tasks/${id}/review.md`, 'Verdict: fail\n');
  assert.equal(nexum(root, 'verify', id).code, 1);
});

test('P1-1: Strict still needs a passing review.md for a `review` mapping', () => {
  const root = makeRepo();
  const id = newTask(root, '--title', 'Strict review', '--slug', 'strict-review', '--paths', 'src/app.js', '--profile', 'strict');
  const c = JSON.parse(read(root, `.nexum/tasks/${id}/contract.json`));
  assert.equal(c.profile.knobs.review, 'independent');
  write(root, `.nexum/tasks/${id}/spec.md`, REVIEW_SPEC);
  const v = nexum(root, 'verify', id);
  assert.equal(v.code, 1);
  assert.match(v.out, /review verdict (missing|pending)/);
});

function localPack(id, commands) {
  const dir = tmpdir('nexum-pack-');
  write(dir, 'nexum-pack.yaml', `schema: nexum.pack/v1\nid: ${id}\nversion: 1.0.0\ncommands:\n${commands}\n`);
  return dir;
}

test('P1-2: a project command overrides a same-id pack command and keeps it required', () => {
  const pack = localPack('team', '  - id: test\n    run: "exit 0"\n    required: true');
  const root = makeRepo({ packs: `packs:\n  - id: team\n    source: ${pack}` });
  // the project's own `test` (sh ok.sh) is marked optional here; the pack requires it
  fs.writeFileSync(path.join(root, '.nexum/project.yaml'),
    read(root, '.nexum/project.yaml').replace('    run: sh ok.sh\n    required: true', '    run: sh fail.sh\n    required: false'));
  write(root, 'fail.sh', 'exit 1\n');
  assert.equal(nexum(root, 'packs', 'sync').code, 0);

  const r = nexum(root, 'resolve', '--paths', 'src/app.js');
  assert.equal(r.code, 0, r.err);
  const chk = nexum(root, 'check', '--json').json();
  assert.match(chk.notes.join('\n'), /command test from pack:team is overridden by the project \(kept required/);

  const id = newTask(root, '--title', 'Cmd', '--slug', 'cmd', '--paths', 'src/app.js');
  write(root, `.nexum/tasks/${id}/spec.md`, LITE_SPEC);
  nexum(root, 'status', id, 'implementing');
  const v = nexum(root, 'verify', id, '--json');
  assert.equal(v.code, 1, 'the overriding run (sh fail.sh) is used and stays required');
  assert.match(v.json().reasons.join('\n'), /command test failed/);
});

test('P1-2: two packs with the same command id fail with a fix-it hint', () => {
  const a = localPack('a', '  - id: lint\n    run: "exit 0"');
  const b = localPack('b', '  - id: lint\n    run: "exit 0"');
  const root = makeRepo({ packs: `packs:\n  - id: a\n    source: ${a}\n  - id: b\n    source: ${b}` });
  assert.equal(nexum(root, 'packs', 'sync').code, 0);
  const r = nexum(root, 'resolve', '--paths', 'src/app.js');
  assert.equal(r.code, 2);
  assert.match(r.err, /duplicate command id "lint".*override the pack commands/);

  // the project can settle it by defining lint itself
  fs.writeFileSync(path.join(root, '.nexum/project.yaml'),
    read(root, '.nexum/project.yaml').replace('commands:\n', 'commands:\n  - id: lint\n    run: "exit 0"\n'));
  assert.equal(nexum(root, 'resolve', '--paths', 'src/app.js').code, 0);
});

test('P1-3: setup writes the managed block once when CLAUDE.md imports AGENTS.md', () => {
  const root = makeRepo();
  fs.rmSync(path.join(root, '.nexum'), { recursive: true });
  write(root, 'AGENTS.md', '# Rules\n');
  write(root, 'CLAUDE.md', '@AGENTS.md\n');
  assert.equal(nexum(root, 'setup', '--write').code, 0);
  assert.equal(read(root, 'AGENTS.md').match(/nexum-spec:begin/g).length, 1);
  assert.equal(read(root, 'CLAUDE.md'), '@AGENTS.md\n');

  // a duplicate block left by an earlier version is removed
  write(root, 'CLAUDE.md', `@AGENTS.md\n\n<!-- nexum-spec:begin -->\nold\n<!-- nexum-spec:end -->\n`);
  const dry = nexum(root, 'setup', '--json').json();
  assert.equal(dry.changes.find((c) => c.file === 'CLAUDE.md').action, 'remove-managed-block');
  nexum(root, 'setup', '--write');
  assert.equal(read(root, 'CLAUDE.md'), '@AGENTS.md\n');
  assert.equal(nexum(root, 'setup', '--json').json().changes.find((c) => c.file === 'CLAUDE.md').action, 'keep');
});

test('space-separated --paths are all kept (agents write `--paths a b`)', () => {
  const root = makeRepo();
  const id = newTask(root, '--title', 'Two paths', '--slug', 'two', '--paths', 'src/app.js', 'src/payments/pay.js');
  const c = JSON.parse(read(root, `.nexum/tasks/${id}/contract.json`));
  assert.deepEqual(c.scope.paths, ['src/app.js', 'src/payments/pay.js']);
  assert.equal(c.profile.id, 'strict', 'the second path still triggers the payments policy');
  const r = nexum(root, 'resolve', '--json', '--paths', 'src/app.js', 'src/payments/pay.js', '--profile', 'lite').json();
  assert.equal(r.profile, 'strict');
});

test('packs sync finishes when one host skill directory is not writable (Codex sandbox protects .agents/)', () => {
  const pack = tmpdir('nexum-pack-');
  fs.cpSync(path.join(path.dirname(new URL(import.meta.url).pathname), '..', 'examples', 'team-pack-acme'), pack, { recursive: true });
  const root = makeRepo({ packs: `packs:\n  - id: acme\n    source: ${pack}` });
  fs.mkdirSync(path.join(root, '.agents'), { recursive: true });
  fs.chmodSync(path.join(root, '.agents'), 0o555);
  try {
    const r = nexum(root, 'packs', 'sync', '--json');
    assert.equal(r.code, 0, r.err);
    const rep = r.json().packs[0];
    assert.deepEqual(rep.skills_not_installed_in, ['.agents/skills']);
    assert.ok(fs.existsSync(path.join(root, '.claude/skills/nexum-pack--acme--api-change/SKILL.md')));
    assert.ok(fs.existsSync(path.join(root, '.nexum/packs.lock.json')), 'the lock is written');
    assert.match(nexum(root, 'packs', 'sync').out, /skills not installed in \.agents\/skills: permission denied/);
  } finally {
    fs.chmodSync(path.join(root, '.agents'), 0o755);
  }
});
