import { createHash } from 'node:crypto';
import { execFileSync, spawnSync } from 'node:child_process';
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

export const PLUGIN_ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..', '..');
export const PLUGIN_VERSION = JSON.parse(fs.readFileSync(path.join(PLUGIN_ROOT, 'package.json'), 'utf8')).version;
export const TOOL_ID = `nexum-spec@${PLUGIN_VERSION}`;

export class UsageError extends Error {}
export class GuardError extends Error {
  constructor(message, details = []) { super(message); this.details = details; }
}

export function sha256(data) {
  return 'sha256:' + createHash('sha256').update(data).digest('hex');
}

export function readText(p) { return fs.readFileSync(p, 'utf8'); }
export function exists(p) { return fs.existsSync(p); }
export function readJson(p) { return JSON.parse(readText(p)); }
export function writeJson(p, value) {
  fs.mkdirSync(path.dirname(p), { recursive: true });
  fs.writeFileSync(p, JSON.stringify(value, null, 2) + '\n');
}
export function writeText(p, text) {
  fs.mkdirSync(path.dirname(p), { recursive: true });
  fs.writeFileSync(p, text);
}

export function nowIso() {
  return process.env.NEXUM_NOW || new Date().toISOString();
}

export function git(root, args, { allowFail = false } = {}) {
  const r = spawnSync('git', args, { cwd: root, encoding: 'utf8', maxBuffer: 64 * 1024 * 1024 });
  if (r.status !== 0) {
    if (allowFail) return null;
    throw new Error(`git ${args.join(' ')} failed: ${(r.stderr || '').trim()}`);
  }
  return r.stdout;
}

export function gitBuffer(root, args) {
  return execFileSync('git', args, { cwd: root, maxBuffer: 256 * 1024 * 1024 });
}

export function findRepoRoot(start = process.cwd()) {
  const out = git(start, ['rev-parse', '--show-toplevel'], { allowFail: true });
  return out ? out.trim() : null;
}

export function globToRegExp(glob) {
  let re = '';
  for (let i = 0; i < glob.length; i++) {
    const c = glob[i];
    if (c === '*') {
      if (glob[i + 1] === '*') {
        const atSegStart = i === 0 || glob[i - 1] === '/';
        const followedBySlash = glob[i + 2] === '/';
        if (atSegStart && followedBySlash) { re += '(?:.*/)?'; i += 2; continue; }
        re += '.*'; i++; continue;
      }
      re += '[^/]*';
    } else if (c === '?') re += '[^/]';
    else if ('\\^$+.()|{}[]'.includes(c)) re += '\\' + c;
    else re += c;
  }
  return new RegExp('^' + re + '$');
}

export function matchesAny(file, globs) {
  return (globs || []).some((g) => globToRegExp(g).test(file));
}

export function parseArgs(argv) {
  const positional = [];
  const flags = {};
  for (let i = 0; i < argv.length; i++) {
    const a = argv[i];
    if (a.startsWith('--')) {
      const eq = a.indexOf('=');
      let key, val;
      if (eq > 0) { key = a.slice(2, eq); val = a.slice(eq + 1); }
      else {
        key = a.slice(2);
        const next = argv[i + 1];
        if (next !== undefined && !next.startsWith('--')) { val = next; i++; } else val = true;
        // Agents often write `--paths a b`; take every following non-flag token as a path.
        if (key === 'paths' && val !== true) {
          const more = [];
          while (argv[i + 1] !== undefined && !argv[i + 1].startsWith('--')) more.push(argv[++i]);
          if (more.length) val = [val, ...more].join(',');
        }
      }
      if (flags[key] === undefined) flags[key] = val;
      else flags[key] = [].concat(flags[key], val);
    } else positional.push(a);
  }
  return { positional, flags };
}

export function list(v) {
  if (v === undefined || v === null || v === true) return [];
  return [].concat(v).flatMap((x) => String(x).split(',')).map((x) => x.trim()).filter(Boolean);
}

export function slugify(title) {
  const s = String(title).toLowerCase().normalize('NFKD').replace(/[^\x00-\x7f]/g, '')
    .replace(/[^a-z0-9]+/g, '-').replace(/^-+|-+$/g, '').slice(0, 48);
  return s;
}
