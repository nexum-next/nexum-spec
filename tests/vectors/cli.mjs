// Observes the internal tool's deterministic functions through its CLI only, so the same
// code generates the golden vectors (from the reference implementation) and checks any other
// implementation against them. See tests/vectors/README.md.
import fs from 'node:fs';
import path from 'node:path';
import { makeRepo, nexum, newTask, write, read, tmpdir, FULL_SPEC } from '../helpers.mjs';

// ---- spec / plan digests (the approval binding) ----------------------------------------

export function specDigester() {
  const root = makeRepo({ policy: false });
  const id = newTask(root, '--title', 'Digest vectors', '--slug', 'digest', '--paths', 'src/app.js');
  const dir = `.nexum/tasks/${id}`;
  return (md) => {
    write(root, `${dir}/spec.md`, md);
    nexum(root, 'verify', id);
    return JSON.parse(read(root, `${dir}/evidence.json`)).runs[0].spec_digest;
  };
}

export function planDigester() {
  const root = makeRepo({ policy: false });
  const id = newTask(root, '--title', 'Plan vectors', '--slug', 'plan', '--paths', 'src/app.js', '--profile', 'strict');
  const dir = `.nexum/tasks/${id}`;
  write(root, `${dir}/spec.md`, FULL_SPEC);
  return (md) => {
    write(root, `${dir}/plan.md`, md);
    const r = nexum(root, 'approve', id, '--by', 'vectors');
    if (r.code !== 0) throw new Error(`approve failed: ${r.err}`);
    const records = JSON.parse(read(root, `${dir}/contract.json`)).approval.records;
    return { spec_digest: records.at(-1).spec_digest, plan_digest: records.at(-1).plan_digest };
  };
}

// ---- YAML subset ------------------------------------------------------------------------
// A document is observed as the `reason` of a policy without `when` (it always matches), which
// `resolve --json` echoes back. Every line is indented by 6, which keeps the document's meaning.

const YAML_HEADER = ['schema: nexum.project/v1', 'name: yaml-vectors', 'packs: []', 'commands: []', 'policy:', '  - id: y', '    reason:'];
export const YAML_LINE_OFFSET = YAML_HEADER.length;

export function yamlParser() {
  const dir = tmpdir('nexum-yaml-');
  return (doc) => {
    const body = doc.split('\n').map((l) => (l === '' ? '' : `      ${l}`)).join('\n');
    write(dir, '.nexum/project.yaml', `${YAML_HEADER.join('\n')}\n${body}\n`);
    const r = nexum(dir, 'resolve', '--json', '--root', dir);
    if (r.code === 0) return { value: r.json().policies[0].reason };
    const m = r.err.match(/project\.yaml: (.*?)(?: \(line (\d+)\))?\n/);
    return { code: r.code, error: m ? m[1] : r.err, line: m && m[2] ? Number(m[2]) - YAML_LINE_OFFSET : null };
  };
}

// ---- globs ------------------------------------------------------------------------------

export function globMatcher() {
  const dir = tmpdir('nexum-glob-');
  return (glob, file) => {
    write(dir, '.nexum/project.yaml', `schema: nexum.project/v1\nname: g\npolicy: [{"id": "g", "when": {"paths": [${JSON.stringify(glob)}]}}]\n`);
    const r = nexum(dir, 'resolve', '--json', '--root', dir, '--paths', file);
    if (r.code !== 0) throw new Error(r.err);
    return r.json().policies.length === 1;
  };
}

// ---- policy resolution ------------------------------------------------------------------

export function projectYaml(config) {
  const lines = ['schema: nexum.project/v1', 'name: policy-vectors', 'packs: []', 'commands: []'];
  if (config.default_profile !== undefined) lines.push(`default_profile: ${JSON.stringify(config.default_profile)}`);
  lines.push(`policy: ${JSON.stringify(config.policies || [])}`);
  if (config.profiles) lines.push(`profiles: ${JSON.stringify(config.profiles)}`);
  return lines.join('\n') + '\n';
}

export function resolver() {
  const dir = tmpdir('nexum-policy-');
  return (config, request) => {
    write(dir, '.nexum/project.yaml', projectYaml(config));
    const args = ['resolve', '--json', '--root', dir];
    if (request.paths && request.paths.length) args.push('--paths', request.paths.join(','));
    if (request.profile) args.push('--profile', request.profile);
    for (const [k, v] of Object.entries(request.overrides || {})) args.push('--override', `${k}=${v}`);
    const r = nexum(dir, ...args);
    if (r.code !== 0) return { code: r.code, error: r.err.trim() };
    const { profiles, ...rest } = r.json();
    return rest;
  };
}

// ---- local (non-git) pack tree digest ---------------------------------------------------

export function treeDigester() {
  return (files) => {
    const pack = tmpdir('nexum-tree-');
    for (const [rel, content] of Object.entries(files)) write(pack, rel, content);
    const root = makeRepo({ policy: false, packs: `packs:\n  - id: t\n    source: ${pack}` });
    const r = nexum(root, 'packs', 'sync', '--json');
    if (r.code !== 0) throw new Error(r.err);
    const commit = r.json().packs[0].commit;
    fs.rmSync(pack, { recursive: true, force: true });
    fs.rmSync(root, { recursive: true, force: true });
    return commit.replace(/^local:/, '');
  };
}

export const VECTORS_DIR = path.dirname(new URL(import.meta.url).pathname);
export const loadVectors = (name) => JSON.parse(fs.readFileSync(path.join(VECTORS_DIR, name), 'utf8'));
