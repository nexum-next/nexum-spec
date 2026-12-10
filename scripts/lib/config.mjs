// Loads the layered configuration: plugin core -> team packs (in order) -> project.
// Profiles are defaults (any layer may tune them); policy floors only ever raise.
import fs from 'node:fs';
import path from 'node:path';
import { parseYaml } from './yaml.mjs';
import { PLUGIN_ROOT, UsageError, exists, readJson, readText, matchesAny, sha256 } from './util.mjs';

export const NEXUM_DIR = '.nexum';

export function loadYamlFile(p) {
  try {
    return parseYaml(readText(p));
  } catch (e) {
    throw new UsageError(`${p}: ${e.message}`);
  }
}

export function loadKnobs() {
  const doc = loadYamlFile(path.join(PLUGIN_ROOT, 'profiles', 'knobs.yaml'));
  const knobs = {};
  for (const [name, def] of Object.entries(doc.knobs)) knobs[name] = def.values;
  return knobs;
}

export function rank(knobs, name, value) {
  const values = knobs[name];
  if (!values) throw new UsageError(`unknown knob: ${name}`);
  const i = values.indexOf(value);
  if (i < 0) throw new UsageError(`invalid value for knob ${name}: ${value} (expected one of ${values.join(', ')})`);
  return i;
}

export function maxKnobs(knobs, a, b) {
  const out = { ...a };
  for (const [k, v] of Object.entries(b || {})) {
    if (out[k] === undefined || rank(knobs, k, v) > rank(knobs, k, out[k])) out[k] = v;
  }
  return out;
}

export function compareKnobs(knobs, actual, floor) {
  // returns list of knobs where actual is below floor
  const below = [];
  for (const [k, v] of Object.entries(floor || {})) {
    if (actual[k] === undefined || rank(knobs, k, actual[k]) < rank(knobs, k, v)) below.push({ knob: k, actual: actual[k], required: v });
  }
  return below;
}

function validateKnobSet(knobs, set, where) {
  for (const [k, v] of Object.entries(set || {})) rank(knobs, k, v);
  return set || {};
}

export function loadCoreProfiles(knobs) {
  const dir = path.join(PLUGIN_ROOT, 'profiles');
  const profiles = {};
  for (const f of fs.readdirSync(dir)) {
    if (!f.endsWith('.yaml') || f === 'knobs.yaml') continue;
    const p = loadYamlFile(path.join(dir, f));
    profiles[p.id] = { id: p.id, level: p.level, description: p.description, knobs: validateKnobSet(knobs, p.knobs, f), source: 'core' };
  }
  return profiles;
}

function normalizePolicy(entry, source) {
  if (!entry || !entry.id) throw new UsageError(`policy entry without id in ${source}`);
  return {
    id: entry.id,
    source,
    paths: entry.when && entry.when.paths ? [].concat(entry.when.paths) : null,
    minimum_profile: entry.minimum_profile || null,
    require: entry.require || {},
    reason: entry.reason || null,
  };
}

export function loadProject(root) {
  const file = path.join(root, NEXUM_DIR, 'project.yaml');
  if (!exists(file)) return null;
  const doc = loadYamlFile(file) || {};
  if (doc.schema !== 'nexum.project/v1') throw new UsageError(`${file}: schema must be nexum.project/v1`);
  return doc;
}

export function packDir(root, pack) {
  return path.join(root, NEXUM_DIR, 'packs', pack.id);
}

export function loadPacksLock(root) {
  const f = path.join(root, NEXUM_DIR, 'packs.lock.json');
  return exists(f) ? readJson(f) : { schema: 'nexum.packs-lock/v1', packs: {} };
}

export function loadPack(root, ref) {
  const dir = packDir(root, ref);
  const manifestPath = path.join(dir, 'nexum-pack.yaml');
  if (!exists(manifestPath)) return { id: ref.id, dir, missing: true };
  const m = loadYamlFile(manifestPath) || {};
  if (m.schema !== 'nexum.pack/v1') throw new UsageError(`${manifestPath}: schema must be nexum.pack/v1`);
  if (m.id !== ref.id) throw new UsageError(`${manifestPath}: id "${m.id}" does not match project reference "${ref.id}"`);
  return { ...m, dir, missing: false };
}

// Resolve everything a task needs from the layered config.
export function loadContext(root) {
  const knobs = loadKnobs();
  const profiles = loadCoreProfiles(knobs);
  const project = loadProject(root);
  const packs = [];
  const policies = [];
  const commands = [];
  const notes = [];
  const lock = loadPacksLock(root);

  const applyProfileOverrides = (overrides, source) => {
    for (const [pid, set] of Object.entries(overrides || {})) {
      if (!profiles[pid]) throw new UsageError(`${source}: overrides unknown profile "${pid}"`);
      validateKnobSet(knobs, set, source);
      profiles[pid] = { ...profiles[pid], knobs: { ...profiles[pid].knobs, ...set }, source };
    }
  };

  if (project) {
    for (const ref of project.packs || []) {
      const pack = loadPack(root, ref);
      packs.push({ ref, pack, lock: lock.packs[ref.id] || null });
      if (pack.missing) continue;
      applyProfileOverrides(pack.profiles, `pack:${pack.id}`);
      for (const p of pack.policy || []) policies.push(normalizePolicy(p, `pack:${pack.id}`));
      for (const c of pack.commands || []) commands.push({ ...c, source: `pack:${pack.id}` });
    }
    applyProfileOverrides(project.profiles, 'project');
    for (const p of project.policy || []) policies.push(normalizePolicy(p, 'project'));
    for (const c of project.commands || []) {
      // A project may redefine how a pack command runs in this repository (e.g. `test`),
      // but a command the pack requires stays required.
      const fromPacks = commands.filter((x) => x.id === c.id && x.source.startsWith('pack:'));
      if (!fromPacks.length) { commands.push({ ...c, source: 'project' }); continue; }
      const packRequired = fromPacks.some((x) => x.required !== false);
      const i = commands.indexOf(fromPacks[0]);
      commands.splice(i, 1, { ...c, required: packRequired || c.required !== false, source: 'project', overrides: fromPacks.map((x) => x.source) });
      for (const x of fromPacks.slice(1)) commands.splice(commands.indexOf(x), 1);
      notes.push(`command ${c.id} from ${fromPacks.map((x) => x.source).join(', ')} is overridden by the project${packRequired && c.required === false ? ' (kept required: a pack requires it)' : ''}`);
    }
  }
  for (const p of policies) {
    if (p.minimum_profile && !profiles[p.minimum_profile]) throw new UsageError(`policy ${p.id} (${p.source}) references unknown profile ${p.minimum_profile}`);
    validateKnobSet(knobs, p.require, `policy ${p.id}`);
  }
  const ids = new Set();
  for (const c of commands) {
    if (!c.id || !c.run) throw new UsageError(`command entries need id and run (${c.source})`);
    if (ids.has(c.id)) throw new UsageError(`duplicate command id "${c.id}" (${c.source}); rename one, or define "${c.id}" in .nexum/project.yaml to override the pack commands`);
    ids.add(c.id);
  }
  return {
    root, knobs, profiles, project, packs, policies, commands, notes,
    defaultProfile: (project && project.default_profile) || 'lite',
  };
}

export function matchPolicies(ctx, files) {
  const matched = [];
  for (const p of ctx.policies) {
    if (!p.paths) { matched.push({ ...p, matched_paths: [] }); continue; }
    const hits = files.filter((f) => matchesAny(f, p.paths));
    if (hits.length) matched.push({ ...p, matched_paths: hits });
  }
  return matched;
}

export function floorFor(ctx, matched) {
  let floor = {};
  let minimumProfile = null;
  for (const p of matched) {
    if (p.minimum_profile) {
      floor = maxKnobs(ctx.knobs, floor, ctx.profiles[p.minimum_profile].knobs);
      if (!minimumProfile || ctx.profiles[p.minimum_profile].level > ctx.profiles[minimumProfile].level) minimumProfile = p.minimum_profile;
    }
    floor = maxKnobs(ctx.knobs, floor, p.require);
  }
  return { floor, minimumProfile };
}

// Effective knobs = max(profile knobs + task overrides, policy floor).
export function effectiveKnobs(ctx, profileId, overrides, floor) {
  const profile = ctx.profiles[profileId];
  if (!profile) throw new UsageError(`unknown profile: ${profileId} (available: ${Object.keys(ctx.profiles).join(', ')})`);
  for (const [k, v] of Object.entries(overrides || {})) rank(ctx.knobs, k, v);
  const requested = { ...profile.knobs, ...(overrides || {}) };
  const effective = maxKnobs(ctx.knobs, requested, floor);
  const clamped = compareKnobs(ctx.knobs, requested, floor);
  return { requested, effective, clamped };
}

export function profileLevelOk(ctx, profileId, minimumProfile) {
  if (!minimumProfile) return true;
  return ctx.profiles[profileId].level >= ctx.profiles[minimumProfile].level;
}

// ---- standards & rules -------------------------------------------------

export function standardSources(ctx) {
  const sources = [];
  for (const { pack } of ctx.packs) if (!pack.missing) sources.push({ name: pack.id, dir: pack.dir });
  sources.push({ name: 'project', dir: path.join(ctx.root, NEXUM_DIR) });
  return sources;
}

export function loadStandards(ctx) {
  const out = [];
  for (const src of standardSources(ctx)) {
    const indexPath = path.join(src.dir, 'standards', 'index.yml');
    if (!exists(indexPath)) continue;
    const index = loadYamlFile(indexPath) || {};
    for (const [folder, files] of Object.entries(index)) {
      for (const [file, meta] of Object.entries(files || {})) {
        const rel = `${folder}/${file}`;
        const p = path.join(src.dir, 'standards', folder, `${file}.md`);
        out.push({
          id: `${src.name}:${rel}`,
          source: src.name,
          description: (meta && meta.description) || '',
          applies_to: (meta && meta.applies_to) ? [].concat(meta.applies_to) : [],
          path: p,
          exists: exists(p),
          digest: exists(p) ? sha256(readText(p)) : null,
        });
      }
    }
  }
  return out;
}

export function unindexedStandards(ctx) {
  const report = [];
  for (const src of standardSources(ctx)) {
    const base = path.join(src.dir, 'standards');
    if (!exists(base)) continue;
    const indexed = new Set(loadStandards(ctx).filter((s) => s.source === src.name).map((s) => s.path));
    const walk = (d) => {
      for (const e of fs.readdirSync(d, { withFileTypes: true })) {
        const p = path.join(d, e.name);
        if (e.isDirectory()) walk(p);
        else if (e.name.endsWith('.md') && e.name.toLowerCase() !== 'readme.md' && !indexed.has(p)) report.push({ source: src.name, path: p });
      }
    };
    walk(base);
  }
  return report;
}

export function loadRules(ctx) {
  const rules = [];
  for (const src of standardSources(ctx)) {
    const dir = path.join(src.dir, 'rules');
    if (!exists(dir)) continue;
    for (const f of fs.readdirSync(dir).sort()) {
      if (!f.endsWith('.md') || f.toLowerCase() === 'readme.md') continue;
      rules.push({ id: `${src.name}:${f.replace(/\.md$/, '')}`, path: path.join(dir, f), source: src.name });
    }
  }
  return rules;
}
