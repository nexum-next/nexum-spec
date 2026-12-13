import test from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';
import { PLUGIN, gitq, head, makeEngineering, makeRepo, nexum, ok, read, sh, tmpdir, write } from './helpers.mjs';

const bin = path.resolve(process.env.NEXUM_SPEC_BIN || path.join(PLUGIN, 'bin', 'nexum'));
const request = { requirement: { title: 'Test defaults' }, sdd: { source: 'third_party', name: 'native', entry: 'host:native', selected_by: 'agent' } };

function fixture() {
  const root = tmpdir();
  const eng = makeEngineering(path.join(root, 'pack'));
  const env = { XDG_CONFIG_HOME: path.join(root, 'config'), HOME: root, NEXUM_SPEC_CONFIG: '', NEXUM_SPEC_STATE_DIR: '' };
  const profile = `  - name: payments
    match:
      repositories: ["git.example.com/pay/**"]
    engineering:
      repository: ${eng}
      ref: main
`;
  function configure(body = profile) {
    write(env.XDG_CONFIG_HOME, 'nexum-spec/config.yaml', 'version: 1\nprofiles:\n' + body);
  }
  configure();
  const app = makeRepo(path.join(root, 'app'), { remote: 'git@git.example.com:pay/api.git' });
  return { root, app, eng, env, configure, profile };
}

test('one user profile tracks two projects, with commit pinning and no per-repo setup', () => {
  const { root, app, eng, env } = fixture();
  const other = makeRepo(path.join(root, 'other'), { remote: 'https://GIT.example.com/pay/sub/web.git' });
  const initial = head(eng);
  assert.equal(ok(app, 'discover', {}, env).engineering.commit, initial);
  const task = ok(app, 'prepare', request, env);
  assert.equal(task.input.engineering.commit, initial);
  for (const repo of [app, other]) {
    const ctx = JSON.parse(sh(repo, bin, ['context', '--paths', 'src/payments/callback.js', '--json'], env)).result;
    assert.equal(ctx.engineering.commit, initial);
    assert.equal(fs.existsSync(path.join(repo, '.harness/config.yaml')), false);
  }
  gitq(eng, 'commit', '--allow-empty', '-qm', 'update');
  for (const repo of [app, other]) assert.equal(ok(repo, 'discover', {}, env).engineering.commit, head(eng));
  assert.equal(nexum(app, 'resume', { task_id: task.task_id }, env).error.code, 'confirmation_required');
  const kept = ok(app, 'resume', { task_id: task.task_id, confirm: { engineering: 'keep' } }, env);
  assert.equal(kept.assets.engineering.commit, initial);
});

test('only matching origins inherit, including HOME fallback and SSH ports', () => {
  const { root, app, env, configure, profile, eng } = fixture();
  configure(profile.replace('git.example.com/', 'git.example.com:2222/'));
  fs.renameSync(env.XDG_CONFIG_HOME, path.join(root, '.config'));
  env.XDG_CONFIG_HOME = '';
  const discover = () => ok(app, 'discover', {}, env).engineering;
  gitq(app, 'remote', 'set-url', 'origin', 'ssh://git@git.example.com:2222/pay/api.git');
  assert.equal(discover().commit, head(eng));
  for (const url of ['ssh://git@git.example.com:2222/payroll/api.git', 'https://git.example.com:2222.evil/pay/api',
    'https://outside.example/path/@git.example.com:2222/pay/api', 'ssh://git@git.example.com:2222/pay/../private/x',
    'git@git.example.com:pay/api', 'https://github.com/personal/api.git', 'file:///git.example.com:2222/pay/app']) {
    gitq(app, 'remote', 'set-url', 'origin', url);
    assert.equal(discover().configured, false, url);
  }
  gitq(app, 'remote', 'remove', 'origin');
  gitq(app, 'remote', 'add', 'upstream', 'ssh://git@git.example.com:2222/pay/app');
  assert.equal(discover().configured, false);
  assert.equal(ok(app, 'prepare', request, env).input.engineering.source, 'builtin');
});

test('defaults fill only engineering, preserving checks, waivers, overrides and write boundaries', () => {
  const { root, app, env, eng } = fixture();
  const config = 'version: 1\nchecks:\n  local-check: node --test\nwaivers:\n  - id: no-console\n    reason: trial\n    approved_by: owner\n    expires_at: "2099-12-31"\n';
  write(app, '.harness/config.yaml', config);
  const policy = () => JSON.parse(sh(app, bin, ['policy', 'explain', '--paths', 'src/payments/x.js', '--json'], env)).result;
  assert.equal(policy().engineering.repository, eng);
  assert.equal(policy().eval.find(item => item.id === 'no-console')?.waived, true);
  assert.match(sh(app, bin, ['policy', 'explain', '--paths', 'src/payments/x.js'], env), /local-check/);
  ok(app, 'setup', { write: true }, env);
  assert.equal(read(app, '.harness/config.yaml'), config);
  const own = makeEngineering(path.join(root, 'own'));
  ok(app, 'setup', { engineering: { repository: own }, write: true }, env);
  assert.equal(policy().engineering.repository, own);
  assert.match(read(app, '.harness/config.yaml'), /local-check/);
  assert.equal(policy().eval.find(item => item.id === 'no-console')?.waived, true);
  ok(app, 'setup', { engineering: null, write: true }, env);
  assert.equal(policy().engineering.repository, eng);
  assert.match(read(app, '.harness/config.yaml'), /local-check/);
  write(app, '.harness/local/managed-config.yaml', `version: 1\nengineering:\n  repository: ${own}\n`);
  assert.equal(policy().engineering.repository, own);
  const external = path.join(root, 'external.yaml');
  write(root, 'external.yaml', 'version: 1\n');
  assert.equal(ok(app, 'prepare', request, { ...env, NEXUM_SPEC_CONFIG: external }).input.engineering.source, 'builtin');
});

test('ambiguous profiles and unsafe scopes are rejected before resolving a source', () => {
  const { app, env, configure, profile } = fixture();
  for (const invalid of [profile + profile.replace('payments', 'another'), profile.replace('git.example.com', '*'),
    profile.replace('pay/**', '**'), profile.replace(/repository: .+/, 'repository: ../pack'),
    profile.replace(/repository: .+/, 'repository: https://user:pass@git.example.com/team/pack'),
    profile.replace('repositories:', 'repositores:')]) {
    configure(invalid);
    assert.equal(nexum(app, 'prepare', request, env).error?.code, 'usage');
  }
});

test('distinct organizations use their own source, including in a linked worktree', () => {
  const { app, root, env, eng, profile, configure } = fixture();
  const second = makeEngineering(path.join(root, 'billing-pack'));
  configure(profile + profile.replace('payments', 'billing').replace('pay/**', 'billing/*').replace(eng, second));
  const worktree = path.join(root, 'linked');
  gitq(app, 'worktree', 'add', '--quiet', '--detach', worktree);
  assert.equal(ok(worktree, 'discover', {}, env).engineering.repository, eng);
  const billing = makeRepo(path.join(root, 'service'), { remote: 'https://git.example.com/billing/web' });
  assert.equal(ok(billing, 'discover', {}, env).engineering.repository, second);
  write(billing, '.harness/config.yaml', 'version: 1\nchecks:\n  lint: node --version\n');
  assert.equal(ok(app, 'discover', { paths: [billing] }, env).engineering.repository, eng);
  gitq(billing, 'remote', 'set-url', 'origin', 'https://git.example.com/billing/other/nested');
  assert.equal(ok(billing, 'discover', {}, env).engineering.configured, false);
});

test('context and eval keep the inherited commit even when the default branch advances', () => {
  const { app, eng, env } = fixture();
  const commit = head(eng);
  sh(app, bin, ['context', '--paths', 'src/main.js', '--query', 'ordinary edit'], env);
  gitq(eng, 'commit', '--allow-empty', '-qm', 'advance');
  write(app, 'src/main.js', 'export const value = 1;\n');
  const result = JSON.parse(sh(app, bin, ['eval', '--json'], env)).result;
  const task = path.join('.harness/tasks', result.task_id);
  assert.ok(read(app, path.join(task, 'input.yaml')).includes(commit));
  assert.ok(fs.existsSync(path.join(app, task, 'output.yaml')));
  assert.ok(!fs.existsSync(path.join(app, '.harness/config.yaml')));
});
