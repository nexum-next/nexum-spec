// Black-box helpers: every test drives Core through its CLI (bin/nexum, or NEXUM_SPEC_BIN) and
// validates every response against contracts/.
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { spawnSync } from 'node:child_process';
import { fileURLToPath } from 'node:url';

export const PLUGIN = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
const BIN = path.resolve(process.env.NEXUM_SPEC_BIN || path.join(PLUGIN, 'bin', 'nexum'));

export function tmpdir(prefix = 'nexum-test-') {
  return fs.realpathSync(fs.mkdtempSync(path.join(os.tmpdir(), prefix)));
}

// One cache per test process, so tests never touch the user's cache.
const CACHE = tmpdir('nexum-cache-');
export const ENV = {
  ...process.env,
  SHELL: '/bin/sh',
  NEXUM_SPEC_CACHE: CACHE,
  GIT_CONFIG_GLOBAL: '/dev/null',
  GIT_CONFIG_NOSYSTEM: '1',
  GIT_AUTHOR_NAME: 't', GIT_AUTHOR_EMAIL: 't@t', GIT_COMMITTER_NAME: 't', GIT_COMMITTER_EMAIL: 't@t',
};

export function sh(cwd, cmd, args, env = {}) {
  const r = spawnSync(cmd, args, { cwd, encoding: 'utf8', env: { ...ENV, ...env } });
  if (r.status !== 0) throw new Error(`${cmd} ${args.join(' ')}: ${r.stderr}`);
  return r.stdout;
}

export function gitq(cwd, ...args) {
  return sh(cwd, 'git', ['-c', 'core.hooksPath=/dev/null', '-c', 'init.defaultBranch=main', ...args]);
}

export function write(root, rel, text) {
  const p = path.join(root, rel);
  fs.mkdirSync(path.dirname(p), { recursive: true });
  fs.writeFileSync(p, text);
}

export function read(root, rel) {
  return fs.readFileSync(path.join(root, rel), 'utf8');
}

// ---- JSON Schema (the subset contracts/ uses) ---------------------------------------------

const schemaCache = new Map();
function loadSchema(file) {
  const abs = path.resolve(file);
  if (!schemaCache.has(abs)) schemaCache.set(abs, JSON.parse(fs.readFileSync(abs, 'utf8')));
  return schemaCache.get(abs);
}

function resolveRef(ref, baseFile) {
  const [file, pointer = ''] = ref.split('#');
  const target = file ? path.resolve(path.dirname(baseFile), file) : baseFile;
  let node = loadSchema(target);
  for (const part of pointer.split('/').filter(Boolean)) node = node[part];
  return { node, file: target };
}

const typeOf = (v) => (v === null ? 'null' : Array.isArray(v) ? 'array' : Number.isInteger(v) ? 'integer' : typeof v);

export function validate(schema, value, file, at = '$') {
  if (schema === true) return [];
  if (schema.$ref) {
    const { node, file: f } = resolveRef(schema.$ref, file);
    return validate(node, value, f, at);
  }
  const errs = [];
  if (schema.type) {
    const types = [].concat(schema.type);
    if (!types.some((t) => t === typeOf(value) || (t === 'number' && typeof value === 'number'))) return [`${at}: expected ${types}, got ${typeOf(value)}`];
  }
  if ('const' in schema && value !== schema.const) errs.push(`${at}: expected ${JSON.stringify(schema.const)}`);
  if (schema.enum && !schema.enum.includes(value)) errs.push(`${at}: ${JSON.stringify(value)} not in ${schema.enum}`);
  if (schema.pattern && typeof value === 'string' && !new RegExp(schema.pattern).test(value)) errs.push(`${at}: ${JSON.stringify(value)} does not match ${schema.pattern}`);
  if (schema.minLength && typeof value === 'string' && value.length < schema.minLength) errs.push(`${at}: too short`);
  if (schema.minimum !== undefined && typeof value === 'number' && value < schema.minimum) errs.push(`${at}: below minimum`);
  if (schema.oneOf) {
    const ok = schema.oneOf.filter((s) => validate(s, value, file, at).length === 0).length;
    if (ok !== 1) errs.push(`${at}: matches ${ok} of oneOf`);
  }
  for (const s of schema.allOf || []) {
    if (s.if) {
      if (validate(s.if, value, file, at).length === 0 && s.then) errs.push(...validate(s.then, value, file, at));
    } else errs.push(...validate(s, value, file, at));
  }
  if (value && typeof value === 'object' && !Array.isArray(value)) {
    for (const k of schema.required || []) if (!(k in value)) errs.push(`${at}: missing ${k}`);
    for (const [k, s] of Object.entries(schema.properties || {})) if (k in value) errs.push(...validate(s, value[k], file, `${at}.${k}`));
    if (schema.additionalProperties === false) for (const k of Object.keys(value)) if (!(schema.properties || {})[k]) errs.push(`${at}: unexpected ${k}`);
  }
  if (Array.isArray(value)) {
    if (schema.minItems && value.length < schema.minItems) errs.push(`${at}: fewer than ${schema.minItems} items`);
    if (schema.items) value.forEach((v, i) => errs.push(...validate(schema.items, v, file, `${at}[${i}]`)));
  }
  return errs;
}

export function validateWith(schemaRel, value) {
  const file = path.join(PLUGIN, 'contracts', schemaRel);
  return validate(loadSchema(file), value, file);
}

// ---- Core ------------------------------------------------------------------------------

const EXIT = { usage: 2, not_found: 2, invalid_task: 2, confirmation_required: 3, locked: 4, conflict: 4, legacy_task: 4, tool_error: 1 };

/** Call Core: nexum(cwd, 'prepare', {...}). Validates the response envelope and result. */
/** The agent-facing verbs: `nexum task <verb> ...args` as text; returns { code, out }. */
export function task(cwd, args, env = {}) {
  const e = { ...ENV, ...env };
  for (const k of Object.keys(e)) if (e[k] === null) delete e[k]; // null removes a variable
  const r = spawnSync(BIN, ['task', ...args], { cwd, encoding: 'utf8', env: e });
  return { code: r.status, out: (r.stdout || '') + (r.stderr || '') };
}

export function nexum(cwd, command, request = {}, env = {}) {
  const body = { version: 1, ...request };
  const reqSchema = path.join(PLUGIN, 'contracts', 'cli', `${command}.request.schema.json`);
  if (fs.existsSync(reqSchema)) {
    const errs = validate(loadSchema(reqSchema), body, reqSchema);
    if (errs.length) throw new Error(`${command}: request does not match its schema: ${errs.join('; ')}`);
  }
  const args = [command, '--json', JSON.stringify(body)];
  const r = spawnSync(BIN, args, { cwd, encoding: 'utf8', env: { ...ENV, ...env } });
  let res;
  try { res = JSON.parse(r.stdout); } catch { throw new Error(`no JSON from ${command} (exit ${r.status}): ${r.stdout}${r.stderr}`); }
  const envErrs = validateWith('cli/envelope.schema.json', res);
  if (envErrs.length) throw new Error(`${command}: envelope invalid: ${envErrs.join('; ')}`);
  if (res.ok) {
    const resultSchema = path.join(PLUGIN, 'contracts', 'cli', `${command}.response.schema.json`);
    if (fs.existsSync(resultSchema)) {
      const errs = validate(loadSchema(resultSchema), res.result, resultSchema);
      if (errs.length) throw new Error(`${command}: result invalid: ${errs.join('; ')}`);
    }
    if (r.status !== 0) throw new Error(`${command}: ok response with exit ${r.status}`);
  } else if (EXIT[res.error.code] !== r.status) {
    throw new Error(`${command}: error ${res.error.code} exited ${r.status}, expected ${EXIT[res.error.code]}`);
  }
  return { code: r.status, res, result: res.result, error: res.error, stderr: r.stderr };
}

/** Like nexum() but throws unless ok. */
export function ok(cwd, command, request = {}, env = {}) {
  const r = nexum(cwd, command, request, env);
  if (!r.res.ok) throw new Error(`${command} failed (${r.res.error.code}): ${r.res.error.message}`);
  return r.result;
}

// ---- task data ---------------------------------------------------------------------------

export function events(home, taskId) {
  const dir = path.join(home, '.harness', 'tasks', taskId, 'runs');
  const all = [];
  for (const f of fs.readdirSync(dir).sort()) {
    for (const line of fs.readFileSync(path.join(dir, f), 'utf8').split('\n').filter(Boolean)) {
      const ev = JSON.parse(line);
      const errs = validateWith('event.schema.json', ev);
      if (errs.length) throw new Error(`event invalid (${f}): ${errs.join('; ')}`);
      all.push(ev);
    }
  }
  return all;
}

export function runFiles(home, taskId) {
  return fs.readdirSync(path.join(home, '.harness', 'tasks', taskId, 'runs')).sort();
}

// ---- fixtures ------------------------------------------------------------------------------

/** A business repository with one commit. `remote` is recorded as origin when given. */
export function makeRepo(dir, { files = {}, remote = null } = {}) {
  fs.mkdirSync(dir, { recursive: true });
  gitq(dir, 'init', '-q', '-b', 'main');
  for (const [rel, text] of Object.entries({ 'README.md': '# app\n', ...files })) write(dir, rel, text);
  gitq(dir, 'add', '-A');
  gitq(dir, 'commit', '-qm', 'init');
  if (remote) gitq(dir, 'remote', 'add', 'origin', remote);
  return dir;
}

export const CUSTOM_SDD = `---
name: careful
description: Custom team SDD for risky changes — spec, plan and a user decision before code, independent review before verify.
---

# Careful
1. Write spec.md and plan.md in the artifacts directory; register both.
2. Show them to the user; record their decision (approval.recorded) before code changes.
3. Implement test-first, run payment-review, verify every AC.
`;

/** The team engineering repository: the Starter Pack plus a custom SDD, tagged v1. */
export function makeEngineering(dir) {
  fs.cpSync(path.join(PLUGIN, 'starter-pack'), dir, { recursive: true });
  write(dir, 'sdd/careful/SKILL.md', CUSTOM_SDD);
  gitq(dir, 'init', '-q', '-b', 'main');
  gitq(dir, 'add', '-A');
  gitq(dir, 'commit', '-qm', 'team engineering v1');
  gitq(dir, 'tag', 'v1');
  return dir;
}

export function head(dir) {
  return sh(dir, 'git', ['rev-parse', 'HEAD']).trim();
}

/** Account-callback fixture: a backend with a duplicate-callback test that fails until fixed. */
export const BACKEND_FILES = {
  'src/payments/callback.js': 'const booked = [];\nexport function onCallback(txId, cents) { booked.push({ txId, cents }); return booked.length; }\nexport const ledger = () => booked;\n',
  'test/duplicate.sh': '#!/bin/sh\ngrep -q "seen.has" src/payments/callback.js || { echo "AC-01 duplicate callback booked twice"; exit 1; }\necho "AC-01 ok"\n',
};
export const FIXED_CALLBACK = 'const booked = [];\nconst seen = new Set();\nexport function onCallback(txId, cents) { if (seen.has(txId)) return booked.length; seen.add(txId); booked.push({ txId, cents }); return booked.length; }\nexport const ledger = () => booked;\n';
