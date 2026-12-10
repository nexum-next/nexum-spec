import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { spawnSync } from 'node:child_process';
import { fileURLToPath } from 'node:url';

export const PLUGIN = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
// The suite is implementation-agnostic: NEXUM_SPEC_BIN points it at any build of the internal
// tool (for example cli/target/release/nexum or bin/nexum). Without it, the JS implementation runs.
const BIN = process.env.NEXUM_SPEC_BIN ? path.resolve(process.env.NEXUM_SPEC_BIN) : null;
const TOOL = path.join(PLUGIN, 'scripts', 'nexum.mjs');

export function tmpdir(prefix = 'nexum-test-') {
  return fs.mkdtempSync(path.join(os.tmpdir(), prefix));
}

export function sh(cwd, cmd, args) {
  const r = spawnSync(cmd, args, { cwd, encoding: 'utf8' });
  if (r.status !== 0) throw new Error(`${cmd} ${args.join(' ')}: ${r.stderr}`);
  return r.stdout;
}

export function gitq(cwd, ...args) {
  return sh(cwd, 'git', ['-c', 'core.hooksPath=/dev/null', '-c', 'user.name=t', '-c', 'user.email=t@t', ...args]);
}

export function nexum(cwd, ...args) {
  const [cmd, pre] = BIN ? [BIN, []] : [process.execPath, [TOOL]];
  const r = spawnSync(cmd, [...pre, ...args], { cwd, encoding: 'utf8', env: { ...process.env, SHELL: '/bin/sh' } });
  return { code: r.status, out: r.stdout, err: r.stderr, json: () => JSON.parse(r.stdout) };
}

export function write(root, rel, text) {
  const p = path.join(root, rel);
  fs.mkdirSync(path.dirname(p), { recursive: true });
  fs.writeFileSync(p, text);
}

export function read(root, rel) {
  return fs.readFileSync(path.join(root, rel), 'utf8');
}

// A git repo with a passing test command and an optional policy.
export function makeRepo({ policy = true, packs = '' } = {}) {
  const root = tmpdir();
  gitq(root, 'init', '-q', '-b', 'main');
  write(root, 'src/app.js', 'module.exports = 1;\n');
  write(root, 'src/payments/pay.js', 'module.exports = 2;\n');
  write(root, 'ok.sh', 'exit 0\n');
  write(root, '.nexum/project.yaml', [
    'schema: nexum.project/v1',
    'name: test',
    'default_profile: lite',
    packs || 'packs: []',
    'commands:',
    '  - id: test',
    '    run: sh ok.sh',
    '    required: true',
    policy ? 'policy:\n  - id: payments\n    when: { paths: ["src/payments/**"] }\n    minimum_profile: strict\n    reason: money' : 'policy: []',
    '',
  ].join('\n'));
  gitq(root, 'add', '-A');
  gitq(root, 'commit', '-qm', 'init');
  return root;
}

export const LITE_SPEC = `# T
## 目标 (Goal)
g
## 范围 (Scope)
- src/app.js
## 验收标准 (Acceptance Criteria)
- AC-01: WHEN x THE SYSTEM SHALL y
## 验证方式 (Verification)
- AC-01: cmd:test
## 计划 (Plan)
1. do
`;

export const FULL_SPEC = `# T
## 目标 (Goal)
g
## 范围 (Scope)
- src/payments/pay.js
## 非目标 (Non-goals)
- none
## 现状 (Current State)
- src/payments/pay.js:1
## 验收标准 (Acceptance Criteria)
- AC-01: WHEN a duplicate callback arrives THE SYSTEM SHALL ignore it
## 设计与决策 (Design & Decisions)
| D-1 | idempotency key | lock | simpler |
## 风险与回退 (Risks & Rollback)
- revert commit
## 验证方式 (Verification)
- AC-01: cmd:test
`;

export function newTask(root, ...args) {
  const r = nexum(root, 'new', '--json', ...args);
  if (r.code !== 0) throw new Error(r.err);
  return r.json().id;
}
