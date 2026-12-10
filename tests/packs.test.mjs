import test from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';
import { makeRepo, nexum, newTask, write, read, gitq, tmpdir, PLUGIN } from './helpers.mjs';

function makePack({ policy = '' } = {}) {
  const dir = tmpdir('nexum-pack-');
  fs.cpSync(path.join(PLUGIN, 'examples', 'team-pack-acme'), dir, { recursive: true });
  if (policy) {
    const p = path.join(dir, 'nexum-pack.yaml');
    fs.writeFileSync(p, fs.readFileSync(p, 'utf8') + policy);
  }
  gitq(dir, 'init', '-q', '-b', 'main');
  gitq(dir, 'add', '-A');
  gitq(dir, 'commit', '-qm', 'v1');
  gitq(dir, 'tag', 'v1.0.0');
  return dir;
}

test('packs sync locks a commit, installs skills, and check detects drift', () => {
  const pack = makePack();
  const root = makeRepo({ packs: `packs:\n  - id: acme\n    source: ${pack}\n    ref: v1.0.0` });
  const s = nexum(root, 'packs', 'sync', '--json');
  assert.equal(s.code, 0, s.err);
  const lock = JSON.parse(read(root, '.nexum/packs.lock.json'));
  assert.match(lock.packs.acme.commit, /^[0-9a-f]{40}$/);
  for (const host of ['.claude/skills', '.agents/skills']) {
    const skill = read(root, `${host}/nexum-pack--acme--api-change/SKILL.md`);
    assert.match(skill, /^name: acme-api-change$/m);
  }
  assert.equal(nexum(root, 'packs', 'status').code, 0);
  assert.equal(nexum(root, 'check').code, 0);

  // a new pack release is not picked up until --update
  write(pack, 'rules/extra.md', '# extra\n');
  gitq(pack, 'add', '-A'); gitq(pack, 'commit', '-qm', 'v1.1'); gitq(pack, 'tag', '-f', 'v1.0.0');
  nexum(root, 'packs', 'sync');
  assert.equal(JSON.parse(read(root, '.nexum/packs.lock.json')).packs.acme.commit, lock.packs.acme.commit);
  nexum(root, 'packs', 'sync', '--update');
  assert.notEqual(JSON.parse(read(root, '.nexum/packs.lock.json')).packs.acme.commit, lock.packs.acme.commit);

  // manual tampering with the checkout is detected
  gitq(path.join(root, '.nexum/packs/acme'), 'checkout', '-q', lock.packs.acme.commit);
  const chk = nexum(root, 'check');
  assert.equal(chk.code, 1);
  assert.match(chk.out, /differs from lock/);
});

test('pack profile defaults and policy floors apply; project cannot lower a pack floor', () => {
  const pack = makePack({ policy: '' });
  const root = makeRepo({ policy: false, packs: `packs:\n  - id: acme\n    source: ${pack}\n    ref: v1.0.0` });
  nexum(root, 'packs', 'sync');
  // pack tunes lite: tests=ac_traced
  let r = nexum(root, 'resolve', '--json', '--paths', 'src/app.js').json();
  assert.equal(r.profile, 'lite');
  assert.equal(r.knobs.tests, 'ac_traced');
  // pack policy on src/billing/** raises to strict
  r = nexum(root, 'resolve', '--json', '--paths', 'src/billing/x.js').json();
  assert.equal(r.profile, 'strict');
  assert.equal(r.policies[0].source, 'pack:acme');
  // a project override of strict cannot undercut the policy floor
  const pj = read(root, '.nexum/project.yaml') + 'profiles:\n  strict: { approval: none }\n';
  write(root, '.nexum/project.yaml', pj);
  r = nexum(root, 'resolve', '--json', '--paths', 'src/billing/x.js').json();
  assert.equal(r.knobs.approval, 'none', 'profile default tuned by the project');
  // ...but a task override below a pack's knob floor is clamped
  const packYaml = path.join(pack, 'nexum-pack.yaml');
  fs.writeFileSync(packYaml, fs.readFileSync(packYaml, 'utf8').replace('minimum_profile: strict', 'minimum_profile: strict\n    require: { approval: before_code }'));
  gitq(pack, 'commit', '-qam', 'require approval'); gitq(pack, 'tag', '-f', 'v1.0.0');
  nexum(root, 'packs', 'sync', '--update');
  r = nexum(root, 'resolve', '--json', '--paths', 'src/billing/x.js', '--override', 'approval=none').json();
  assert.equal(r.knobs.approval, 'before_code');
  assert.ok(r.clamped.some((c) => c.knob === 'approval'));
});

test('standards: list ranks by query/path, inject records digests, drift is reported', () => {
  const pack = makePack();
  const root = makeRepo({ packs: `packs:\n  - id: acme\n    source: ${pack}\n    ref: v1.0.0` });
  nexum(root, 'packs', 'sync');
  write(root, '.nexum/standards/index.yml', 'db:\n  ids:\n    description: Use ULIDs for primary keys\n');
  write(root, '.nexum/standards/db/ids.md', '# ULIDs\n');
  write(root, '.nexum/standards/db/orphan.md', '# not indexed\n');
  const l = nexum(root, 'standards', 'list', '--json', '--query', 'error response').json();
  assert.equal(l.standards[0].id, 'acme:api/error-format');
  assert.ok(l.standards.some((s) => s.id === 'project:db/ids'));
  const idx = nexum(root, 'standards', 'index', '--json').json();
  assert.ok(idx.unindexed.some((u) => u.path.endsWith('orphan.md')));
  const id = newTask(root, '--title', 'x', '--slug', 'x', '--paths', 'src/app.js');
  const inj = nexum(root, 'standards', 'inject', id, 'project:db/ids', 'acme:api/error-format');
  assert.equal(inj.code, 0, inj.err);
  assert.match(inj.out, /ULIDs/);
  const c = JSON.parse(read(root, `.nexum/tasks/${id}/contract.json`));
  assert.equal(c.capabilities.standards.length, 2);
  write(root, '.nexum/standards/db/ids.md', '# ULIDs v2\n');
  assert.match(nexum(root, 'check').out, /changed since injection/);
  assert.equal(nexum(root, 'standards', 'inject', id, 'nope:x').code, 2);
});

test('setup is idempotent and never rewrites content outside its managed block', () => {
  const root = makeRepo();
  fs.rmSync(path.join(root, '.nexum'), { recursive: true });
  write(root, 'package.json', JSON.stringify({ scripts: { test: 'vitest run', lint: 'eslint .' } }));
  write(root, 'pnpm-lock.yaml', '');
  write(root, 'AGENTS.md', '# Our rules\n\nKeep this.\n');
  const dry = nexum(root, 'setup', '--json').json();
  assert.equal(dry.written, false);
  assert.ok(!fs.existsSync(path.join(root, '.nexum/project.yaml')));
  assert.equal(nexum(root, 'setup', '--write').code, 0);
  const pj = read(root, '.nexum/project.yaml');
  assert.match(pj, /run: "pnpm test"/);
  assert.match(pj, /run: "pnpm lint"/);
  nexum(root, 'setup', '--write');
  const agents = read(root, 'AGENTS.md');
  assert.match(agents, /^# Our rules\n\nKeep this\.\n/);
  assert.equal(agents.match(/nexum-spec:begin/g).length, 1);
  assert.equal(read(root, '.gitignore').match(/\.nexum\/packs\//g).length, 1);
  assert.match(read(root, 'CLAUDE.md'), /nexum-spec:begin/);
  assert.equal(nexum(root, 'check').code, 0);
});

test('non-git directories are rejected for tasks', () => {
  const dir = tmpdir();
  write(dir, '.nexum/project.yaml', 'schema: nexum.project/v1\nname: x\n');
  const r = nexum(dir, 'new', '--title', 'x', '--root', dir);
  assert.equal(r.code, 2);
  assert.match(r.err, /not a git repository/);
});
