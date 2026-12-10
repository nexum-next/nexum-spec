#!/usr/bin/env node
// Nexum Spec internal tool. Called by the plugin's Skills, never by end users directly.
// It only does what must not rest on an agent's say-so: resolving policy floors,
// digesting approved contracts, running verification commands, and checking state.
import fs from 'node:fs';
import path from 'node:path';
import { spawnSync } from 'node:child_process';
import {
  NEXUM_DIR, loadContext, matchPolicies, floorFor, effectiveKnobs, compareKnobs, profileLevelOk,
  loadStandards, unindexedStandards, loadRules, loadPacksLock, loadProject, loadYamlFile,
} from './lib/config.mjs';
import {
  parseAcceptanceCriteria, parseVerificationMap, missingSections, REQUIRED_SECTIONS, parseSections,
} from './lib/spec.mjs';
import {
  CONTRACT_SCHEMA, EVIDENCE_SCHEMA, STATUSES, TERMINAL, listTaskIds, loadTask, saveContract, taskDir,
  currentDigests, approvalState, candidate, sameCandidate, changedFiles, headCommit, transition,
} from './lib/task.mjs';
import {
  PLUGIN_ROOT, TOOL_ID, UsageError, GuardError, exists, readText, writeText, writeJson, readJson, nowIso,
  git, findRepoRoot, parseArgs, list, slugify, sha256, globToRegExp,
} from './lib/util.mjs';

const HELP = `nexum (internal tool of the nexum-spec plugin)

  setup [--write] [--name N]            detect commands, write .nexum/project.yaml, managed block, .gitignore
  packs sync [--update] | packs status  check out team packs at locked commits, install pack skills
  resolve [--paths a,b] [--profile p] [--override k=v]
                                        policy floor + effective knobs for planned paths
  new --title T [--slug s] [--profile p] [--paths a,b] [--route new|update] [--reason R]
      [--source-type chat|issue|doc] [--source-ref R] [--practices builtin|superpowers] [--override k=v]
  tasks [--all]                         list tasks and their state
  candidate                             print the current verification candidate without running checks
  profile <task> <profile> --reason R   raise a task's profile in place (no downgrade)
  approve <task> --by NAME [--note N]   record human approval bound to current spec/plan digests
  status <task> <status> [--reason R] [--by NAME]
  standards list [--paths a,b] [--query words] | standards inject <task> <id...> | standards index
  verify <task> [--only cmd1,cmd2]      run commands, trace ACs, re-check policy on the real diff, write evidence
  verify <task> --manual AC-02 --note "what was checked" --by NAME
  check [<task>]                        validate config, packs, contracts, approvals and evidence (CI-friendly)

Global: --json for machine output, --root DIR to override the repository root.`;

// ---------------------------------------------------------------------------

function out(flags, human, data) {
  if (flags.json) process.stdout.write(JSON.stringify(data, null, 2) + '\n');
  else process.stdout.write(human.replace(/\n*$/, '\n'));
}

function parseOverrides(flags) {
  const o = {};
  for (const kv of [].concat(flags.override || [])) {
    if (kv === true) continue;
    const [k, v] = String(kv).split('=');
    if (!k || !v) throw new UsageError(`--override expects knob=value, got ${kv}`);
    o[k.trim()] = v.trim();
  }
  return o;
}

function fmtKnobs(k) {
  return Object.entries(k).map(([a, b]) => `${a}=${b}`).join(' ');
}

function formatCandidate(snapshot) {
  return `${snapshot.head || 'no-commit'}${snapshot.dirty ? '+dirty' : ''} ${snapshot.worktree_digest}`;
}

function render(tpl, vars) {
  return tpl.replace(/\{\{(\w+)\}\}/g, (_, k) => (vars[k] !== undefined ? vars[k] : ''));
}

function template(name) {
  return readText(path.join(PLUGIN_ROOT, 'templates', name));
}

function requireGit(root) {
  if (!findRepoRoot(root)) throw new UsageError(`${root} is not a git repository; Nexum Spec needs git to bind evidence to code.`);
}

// ---------------------------------------------------------------------------
// setup

function detectCommands(root) {
  const cmds = [];
  const add = (id, run, required = true) => { if (!cmds.some((c) => c.id === id)) cmds.push({ id, run, required }); };
  const pkgPath = path.join(root, 'package.json');
  if (exists(pkgPath)) {
    let pm = 'npm';
    if (exists(path.join(root, 'pnpm-lock.yaml'))) pm = 'pnpm';
    else if (exists(path.join(root, 'yarn.lock'))) pm = 'yarn';
    else if (exists(path.join(root, 'bun.lockb')) || exists(path.join(root, 'bun.lock'))) pm = 'bun';
    const scripts = (readJson(pkgPath).scripts) || {};
    const run = (s) => (pm === 'npm' ? `npm run ${s}` : `${pm} ${s}`);
    for (const s of ['lint', 'typecheck', 'test', 'build']) {
      if (scripts[s] && !/no test specified/.test(scripts[s])) add(s, s === 'test' && pm === 'npm' ? 'npm test' : run(s), s !== 'build');
    }
  }
  if (exists(path.join(root, 'go.mod'))) { add('vet', 'go vet ./...'); add('test', 'go test ./...'); }
  if (exists(path.join(root, 'Cargo.toml'))) { add('test', 'cargo test'); add('lint', 'cargo clippy -- -D warnings', false); }
  if (exists(path.join(root, 'pyproject.toml')) || exists(path.join(root, 'pytest.ini'))) add('test', 'python -m pytest -q');
  if (exists(path.join(root, 'pom.xml'))) add('test', 'mvn -q test');
  if (exists(path.join(root, 'build.gradle')) || exists(path.join(root, 'build.gradle.kts'))) add('test', exists(path.join(root, 'gradlew')) ? './gradlew test' : 'gradle test');
  if (!cmds.length && exists(path.join(root, 'Makefile'))) {
    const mk = readText(path.join(root, 'Makefile'));
    for (const t of ['lint', 'test']) if (new RegExp(`^${t}:`, 'm').test(mk)) add(t, `make ${t}`);
  }
  return cmds;
}

function yamlStr(s) {
  return /^[\w./@:+-]+$/.test(s) && !/^(true|false|null|~|\d)/.test(s) ? s : JSON.stringify(s);
}

function managedBlock(ctx) {
  const rules = ctx ? loadRules(ctx) : [];
  const lines = rules.length
    ? ['', '**必须遵守的规则**（开始任务前阅读；与本文件冲突时以更严格者为准）：', ...rules.map((r) => `- \`${path.relative(ctx.root, r.path)}\``)]
    : [];
  return render(template('managed-block.md'), { rules: lines.join('\n') }).trimEnd() + '\n';
}

function upsertBlock(text, block) {
  const re = /<!-- nexum-spec:begin -->[\s\S]*?<!-- nexum-spec:end -->\n?/;
  if (re.test(text)) return text.replace(re, block);
  return (text.trimEnd() ? text.trimEnd() + '\n\n' : '') + block;
}

const IMPORTS_AGENTS = /^\s*@(\.\/)?AGENTS\.md\s*$/m;

function removeBlock(text) {
  const re = /\n*<!-- nexum-spec:begin -->[\s\S]*?<!-- nexum-spec:end -->\n?/;
  return re.test(text) ? text.replace(re, '\n').replace(/\n+$/, '\n') : text;
}

const GITIGNORE_LINES = [`${NEXUM_DIR}/packs/`, '.claude/skills/nexum-pack--*/', '.agents/skills/nexum-pack--*/'];

function cmdSetup(root, flags) {
  const changes = [];
  const projectPath = path.join(root, NEXUM_DIR, 'project.yaml');
  let projectText = null;
  if (!exists(projectPath)) {
    const cmds = detectCommands(root);
    const name = flags.name || path.basename(root);
    const commandsYaml = cmds.length
      ? cmds.map((c) => `  - id: ${c.id}\n    run: ${yamlStr(c.run)}\n    required: ${c.required}`).join('\n')
      : '  []  # no build/test commands detected; add them, e.g.\n  # - id: test\n  #   run: npm test\n  #   required: true';
    projectText = render(template('project.yaml'), { name: yamlStr(name), commands: commandsYaml })
      .replace('commands:\n  []', 'commands: []');
    changes.push({ file: path.relative(root, projectPath), action: 'create', detected_commands: cmds });
  } else {
    changes.push({ file: path.relative(root, projectPath), action: 'keep' });
  }

  let ctx = null;
  try { if (!projectText) ctx = loadContext(root); } catch { ctx = null; }
  const block = managedBlock(ctx);
  const instructionFiles = ['AGENTS.md', 'CLAUDE.md'];
  const newTexts = {};
  for (const f of instructionFiles) {
    const p = path.join(root, f);
    const before = exists(p) ? readText(p) : '';
    // CLAUDE.md that imports AGENTS.md already gets the block from there; writing it twice
    // would load the same instructions twice.
    if (f === 'CLAUDE.md' && IMPORTS_AGENTS.test(before)) {
      const after = removeBlock(before);
      newTexts[f] = after;
      changes.push({ file: f, action: before === after ? 'keep' : 'remove-managed-block', note: 'imports AGENTS.md' });
      continue;
    }
    const after = upsertBlock(before, block);
    newTexts[f] = after;
    changes.push({ file: f, action: before === after ? 'keep' : (before ? 'update-managed-block' : 'create') });
  }
  const giPath = path.join(root, '.gitignore');
  const gi = exists(giPath) ? readText(giPath) : '';
  const missing = GITIGNORE_LINES.filter((l) => !gi.split('\n').includes(l));
  if (missing.length) changes.push({ file: '.gitignore', action: 'append', lines: missing });

  if (flags.write) {
    if (projectText) writeText(projectPath, projectText);
    for (const f of instructionFiles) writeText(path.join(root, f), newTexts[f]);
    if (missing.length) writeText(giPath, (gi && !gi.endsWith('\n') ? gi + '\n' : gi) + '# nexum-spec\n' + missing.join('\n') + '\n');
  }
  const human = [
    flags.write ? 'Applied:' : 'Planned changes (dry run; re-run with --write after the user agrees):',
    ...changes.map((c) => `  ${c.action.padEnd(20)} ${c.file}${c.detected_commands ? `  (commands: ${c.detected_commands.map((x) => `${x.id}=${x.run}`).join('; ') || 'none detected'})` : ''}${c.lines ? `  (${c.lines.join(', ')})` : ''}${c.note ? `  (${c.note})` : ''}`),
    ...(flags.write && changes.some((c) => c.action !== 'keep') ? ['next: commit these files before the first task, so they are not reported as task changes'] : []),
  ].join('\n');
  out(flags, human, { written: !!flags.write, changes, managed_block: block });
}

// ---------------------------------------------------------------------------
// packs

function isLocalSource(s) { return /^(\.{1,2}\/|\/|~\/|file:)/.test(s); }

function treeDigest(dir) {
  const parts = [];
  const walk = (d) => {
    for (const e of fs.readdirSync(d, { withFileTypes: true }).sort((a, b) => a.name.localeCompare(b.name))) {
      if (e.name === '.git') continue;
      const p = path.join(d, e.name);
      if (e.isDirectory()) walk(p);
      else parts.push(path.relative(dir, p), fs.readFileSync(p));
    }
  };
  walk(dir);
  return sha256(Buffer.concat(parts.map((x) => (Buffer.isBuffer(x) ? x : Buffer.from(x + '\0')))));
}

const SKILL_HOSTS = ['.claude/skills', '.agents/skills'];
const denied = (e) => e && ['EPERM', 'EACCES', 'EROFS'].includes(e.code);

// Installs a pack's skills for every host. A host directory that cannot be written (Codex's
// workspace-write sandbox protects .agents/) is skipped and reported, not fatal.
function installPackSkills(root, packId, dest) {
  const installed = [];
  const blocked = new Set();
  const skillsDir = path.join(dest, 'skills');
  const attempt = (host, fn) => {
    if (blocked.has(host)) return;
    try { fn(); } catch (e) { if (denied(e)) blocked.add(host); else throw e; }
  };
  for (const host of SKILL_HOSTS) {
    const base = path.join(root, host);
    if (!exists(base)) continue;
    attempt(host, () => {
      for (const e of fs.readdirSync(base)) if (e.startsWith(`nexum-pack--${packId}--`)) fs.rmSync(path.join(base, e), { recursive: true, force: true });
    });
  }
  if (exists(skillsDir)) {
    for (const e of fs.readdirSync(skillsDir, { withFileTypes: true })) {
      if (!e.isDirectory() || !exists(path.join(skillsDir, e.name, 'SKILL.md'))) continue;
      const name = `nexum-pack--${packId}--${e.name}`;
      for (const host of SKILL_HOSTS) {
        attempt(host, () => {
          const target = path.join(root, host, name);
          fs.cpSync(path.join(skillsDir, e.name), target, { recursive: true });
          const sp = path.join(target, 'SKILL.md');
          writeText(sp, readText(sp).replace(/^name:\s*(.+)$/m, (_, n) => `name: ${packId}-${n.trim()}`));
        });
      }
      installed.push(`${packId}-${e.name}`);
    }
  }
  return { installed, blocked: [...blocked] };
}

function cmdPacks(root, sub, flags) {
  const project = loadProject(root);
  if (!project) throw new UsageError('no .nexum/project.yaml; run setup first');
  const lockPath = path.join(root, NEXUM_DIR, 'packs.lock.json');
  const lock = loadPacksLock(root);
  const report = [];
  for (const ref of project.packs || []) {
    if (!ref.id || !ref.source) throw new UsageError('each pack needs id and source');
    const dest = path.join(root, NEXUM_DIR, 'packs', ref.id);
    const locked = lock.packs[ref.id];
    if (sub === 'status') {
      const present = exists(path.join(dest, 'nexum-pack.yaml'));
      let actual = null;
      if (present) actual = exists(path.join(dest, '.git')) ? git(dest, ['rev-parse', 'HEAD']).trim() : `local:${treeDigest(dest)}`;
      report.push({ id: ref.id, ref: ref.ref || null, locked: locked ? locked.commit : null, actual, ok: !!locked && present && actual === locked.commit && (locked.ref || null) === (ref.ref || null) });
      continue;
    }
    if (sub !== 'sync') throw new UsageError('usage: packs sync [--update] | packs status');
    const src = isLocalSource(ref.source) ? path.resolve(root, ref.source.replace(/^file:/, '').replace(/^~\//, `${process.env.HOME}/`)) : ref.source;
    let commit;
    const srcIsGit = !isLocalSource(ref.source) || exists(path.join(src, '.git'));
    if (srcIsGit) {
      if (!exists(path.join(dest, '.git'))) {
        fs.rmSync(dest, { recursive: true, force: true });
        fs.mkdirSync(path.dirname(dest), { recursive: true });
        const r = spawnSync('git', ['clone', '--quiet', src, dest], { encoding: 'utf8' });
        if (r.status !== 0) throw new UsageError(`cannot clone pack ${ref.id} from ${ref.source}: ${r.stderr.trim()}`);
      } else {
        git(dest, ['fetch', '--quiet', '--tags', '--force', 'origin']);
      }
      const refChanged = !locked || (locked.ref || null) !== (ref.ref || null);
      let target;
      if (locked && !flags.update && !refChanged) target = locked.commit;
      else {
        const want = ref.ref || 'HEAD';
        target = (git(dest, ['rev-parse', '--verify', '-q', `origin/${want}^{commit}`], { allowFail: true })
          || git(dest, ['rev-parse', '--verify', '-q', `${want}^{commit}`], { allowFail: true }) || '').trim();
        if (!target) throw new UsageError(`pack ${ref.id}: ref "${want}" not found in ${ref.source}`);
      }
      git(dest, ['checkout', '--quiet', '--detach', target]);
      commit = target;
    } else {
      fs.rmSync(dest, { recursive: true, force: true });
      fs.cpSync(src, dest, { recursive: true });
      commit = `local:${treeDigest(dest)}`;
    }
    const manifest = loadYamlFile(path.join(dest, 'nexum-pack.yaml'));
    if (!manifest || manifest.id !== ref.id) throw new UsageError(`pack ${ref.id}: nexum-pack.yaml missing or id mismatch`);
    const { installed: skills, blocked } = installPackSkills(root, ref.id, dest);
    lock.packs[ref.id] = { source: ref.source, ref: ref.ref || null, commit, version: manifest.version || null, synced_at: nowIso(), skills };
    report.push({ id: ref.id, commit, version: manifest.version || null, skills, skills_not_installed_in: blocked });
  }
  if (sub === 'sync') {
    for (const id of Object.keys(lock.packs)) if (!(project.packs || []).some((p) => p.id === id)) delete lock.packs[id];
    writeJson(lockPath, lock);
  }
  const human = report.length
    ? report.map((r) => sub === 'status'
      ? `${r.ok ? 'ok     ' : 'STALE  '} ${r.id}  ref=${r.ref} locked=${r.locked} actual=${r.actual}`
      : `synced ${r.id}@${r.version || '?'}  ${r.commit}${r.skills.length ? `  skills: ${r.skills.join(', ')}` : ''}${r.skills_not_installed_in && r.skills_not_installed_in.length ? `\n  ! skills not installed in ${r.skills_not_installed_in.join(', ')}: permission denied (e.g. the Codex sandbox protects .agents/). Run packs sync again with write access to that directory, then restart the agent.` : ''}`).join('\n')
    : 'no packs configured in .nexum/project.yaml';
  out(flags, human, { packs: report });
  if (sub === 'status' && report.some((r) => !r.ok)) process.exitCode = 1;
}

// ---------------------------------------------------------------------------
// resolve / new / profile

function resolveFor(ctx, files, profileId, overrides) {
  const matched = matchPolicies(ctx, files);
  const { floor, minimumProfile } = floorFor(ctx, matched);
  let profile = profileId || ctx.defaultProfile;
  let raised = null;
  if (!ctx.profiles[profile]) throw new UsageError(`unknown profile: ${profile} (available: ${Object.keys(ctx.profiles).join(', ')})`);
  if (!profileLevelOk(ctx, profile, minimumProfile)) { raised = { from: profile, to: minimumProfile }; profile = minimumProfile; }
  const eff = effectiveKnobs(ctx, profile, overrides, floor);
  return { profile, raised, matched, floor, minimumProfile, ...eff };
}

function cmdResolve(root, flags) {
  const ctx = loadContext(root);
  const files = list(flags.paths);
  const r = resolveFor(ctx, files, flags.profile, parseOverrides(flags));
  const human = [
    `profile: ${r.profile}${r.raised ? `  (raised from ${r.raised.from}: policy requires at least ${r.raised.to})` : ''}`,
    `knobs:   ${fmtKnobs(r.effective)}`,
    r.clamped.length ? `clamped by policy: ${r.clamped.map((c) => `${c.knob} ${c.actual}->${c.required}`).join(', ')}` : null,
    r.matched.length ? `policies: ${r.matched.map((p) => `${p.id} [${p.source}]${p.minimum_profile ? ` min=${p.minimum_profile}` : ''}${p.reason ? ` — ${p.reason}` : ''}`).join('; ')}` : 'policies: none matched',
  ].filter(Boolean).join('\n');
  out(flags, human, {
    profile: r.profile, raised: r.raised, knobs: r.effective, clamped: r.clamped, minimum_profile: r.minimumProfile,
    policies: r.matched.map((p) => ({ id: p.id, source: p.source, minimum_profile: p.minimum_profile, require: p.require, reason: p.reason, matched_paths: p.matched_paths })),
    profiles: Object.fromEntries(Object.entries(ctx.profiles).map(([k, v]) => [k, { level: v.level, knobs: v.knobs, description: v.description }])),
  });
}

function writeTaskArtifacts(task, knobs, title) {
  const vars = { title, id: task.contract.identity.id, profile: task.contract.profile.id };
  if (!exists(task.files.spec)) writeText(task.files.spec, render(template(knobs.spec_depth === 'full' ? 'spec-full.md' : 'spec-brief.md'), vars));
  else {
    const missing = missingSections(readText(task.files.spec), REQUIRED_SECTIONS[knobs.spec_depth]);
    if (missing.length) {
      const full = parseSections(render(template('spec-full.md'), vars));
      const headings = render(template('spec-full.md'), vars).split('\n').filter((l) => l.startsWith('## '));
      const add = headings.filter((h) => missing.includes(h.replace(/^##\s+/, '').match(/\(([^)]+)\)/)[1].toLowerCase()))
        .map((h) => `${h}\n${full[h.replace(/^##\s+/, '').match(/\(([^)]+)\)/)[1].toLowerCase()]}\n`);
      writeText(task.files.spec, readText(task.files.spec).trimEnd() + '\n\n' + add.join('\n'));
    }
  }
  if (knobs.plan === 'file' && !exists(task.files.plan)) writeText(task.files.plan, render(template('plan.md'), vars));
  if (knobs.review === 'independent' && !exists(task.files.review)) writeText(task.files.review, render(template('review.md'), vars));
}

function cmdNew(root, flags) {
  requireGit(root);
  const ctx = loadContext(root);
  const title = flags.title;
  if (!title || title === true) throw new UsageError('new requires --title');
  const route = flags.route || 'new';
  if (!['new', 'update'].includes(route)) throw new UsageError('--route must be new or update (direct work needs no task)');
  const files = list(flags.paths);
  const overrides = parseOverrides(flags);
  const r = resolveFor(ctx, files, flags.profile, overrides);
  const d0 = new Date(nowIso());
  const date = `${d0.getFullYear()}${String(d0.getMonth() + 1).padStart(2, '0')}${String(d0.getDate()).padStart(2, '0')}`;
  let slug = (flags.slug && flags.slug !== true ? slugify(flags.slug) : slugify(title)) || Math.random().toString(16).slice(2, 8);
  let id = `${date}-${slug}`;
  for (let n = 2; exists(taskDir(root, id)); n++) id = `${date}-${slug}-${n}`;
  const lock = loadPacksLock(root);
  const practices = flags.practices && flags.practices !== true ? flags.practices : 'builtin';
  const contract = {
    schema: CONTRACT_SCHEMA,
    identity: {
      id, title, revision: 1, created_at: nowIso(), created_by: flags.by && flags.by !== true ? flags.by : null,
      source: { type: flags['source-type'] && flags['source-type'] !== true ? flags['source-type'] : 'chat', ref: flags['source-ref'] && flags['source-ref'] !== true ? flags['source-ref'] : null },
      tool: TOOL_ID,
    },
    route: { decision: route, reason: flags.reason && flags.reason !== true ? flags.reason : null },
    scope: { paths: files, risk: { level: r.minimumProfile === 'strict' || r.profile === 'strict' ? 'high' : 'unknown', signals: r.matched.map((p) => p.reason || p.id) } },
    profile: { id: r.profile, requested: flags.profile && flags.profile !== true ? flags.profile : ctx.defaultProfile, overrides, knobs: r.effective, floor: r.floor, history: r.raised ? [{ at: nowIso(), from: r.raised.from, to: r.raised.to, reason: 'policy floor' }] : [] },
    policies: r.matched.map((p) => ({ id: p.id, source: p.source, minimum_profile: p.minimum_profile, require: p.require, reason: p.reason, matched_paths: p.matched_paths })),
    capabilities: {
      plugin: TOOL_ID,
      practices,
      packs: Object.entries(lock.packs).map(([pid, l]) => ({ id: pid, ref: l.ref, commit: l.commit, version: l.version })),
      standards: [],
    },
    approval: { required: r.effective.approval === 'before_code', records: [] },
    lifecycle: { status: 'draft', base_commit: headCommit(root), history: [{ at: nowIso(), from: null, to: 'draft', reason: 'created', by: null }] },
  };
  const dir = taskDir(root, id);
  fs.mkdirSync(dir, { recursive: true });
  const task = { id, dir, contractPath: path.join(dir, 'contract.json'), contract, files: { spec: path.join(dir, 'spec.md'), plan: path.join(dir, 'plan.md'), review: path.join(dir, 'review.md') } };
  writeTaskArtifacts(task, r.effective, title);
  saveContract(task);
  const created = ['contract.json', 'spec.md', ...(exists(task.files.plan) ? ['plan.md'] : []), ...(exists(task.files.review) ? ['review.md'] : [])];
  const human = [
    `created ${path.relative(root, dir)}/ (${created.join(', ')})`,
    `profile: ${r.profile}${r.raised ? `  (raised from ${r.raised.from} by policy)` : ''}`,
    `knobs:   ${fmtKnobs(r.effective)}`,
    r.matched.length ? `policies: ${r.matched.map((p) => p.reason ? `${p.id} — ${p.reason}` : p.id).join('; ')}` : null,
    contract.approval.required ? 'approval: required before business code changes' : 'approval: not required',
  ].filter(Boolean).join('\n');
  out(flags, human, { id, dir: path.relative(root, dir), created, contract });
}

function cmdProfile(root, positional, flags) {
  const [id, to] = positional;
  if (!to) throw new UsageError('usage: profile <task> <profile> --reason R');
  if (!flags.reason || flags.reason === true) throw new UsageError('changing a profile requires --reason');
  requireGit(root);
  const ctx = loadContext(root);
  const task = loadTask(root, id);
  const c = task.contract;
  if (TERMINAL.has(c.lifecycle.status)) throw new GuardError(`${id} is ${c.lifecycle.status}`);
  if (!ctx.profiles[to]) throw new UsageError(`unknown profile: ${to}`);
  const fromLevel = ctx.profiles[c.profile.id] ? ctx.profiles[c.profile.id].level : 0;
  if (ctx.profiles[to].level < fromLevel) throw new GuardError(`downgrading ${c.profile.id} -> ${to} is not supported; create a new task if the scope really shrank`);
  const files = [...new Set([...c.scope.paths, ...changedFiles(root, c.lifecycle.base_commit)])];
  const overrides = { ...c.profile.overrides, ...parseOverrides(flags) };
  const r = resolveFor(ctx, files, to, overrides);
  const before = c.profile.id;
  c.profile = { ...c.profile, id: r.profile, overrides, knobs: r.effective, floor: r.floor, history: [...c.profile.history, { at: nowIso(), from: before, to: r.profile, reason: flags.reason }] };
  c.policies = r.matched.map((p) => ({ id: p.id, source: p.source, minimum_profile: p.minimum_profile, require: p.require, reason: p.reason, matched_paths: p.matched_paths }));
  const needApproval = r.effective.approval === 'before_code';
  const wasRequired = c.approval.required;
  c.approval.required = needApproval;
  writeTaskArtifacts(task, r.effective, c.identity.title);
  const reloaded = loadTask(root, id);
  reloaded.contract = c;
  if (needApproval && !approvalState(reloaded).valid && ['approved', 'implementing', 'verifying'].includes(c.lifecycle.status)) {
    transition(reloaded, 'draft', { reason: `profile ${before} -> ${r.profile}: approval required before continuing`, at: nowIso() });
  }
  saveContract(reloaded);
  const human = [
    `${id}: ${before} -> ${r.profile} (${flags.reason})`,
    `knobs:  ${fmtKnobs(r.effective)}`,
    needApproval && !wasRequired ? 'approval: now required — complete the missing spec sections and plan, then ask for approval' : null,
    `status: ${c.lifecycle.status}`,
  ].filter(Boolean).join('\n');
  out(flags, human, { id, from: before, to: r.profile, knobs: r.effective, status: c.lifecycle.status });
}

// ---------------------------------------------------------------------------
// approve / status / tasks

function cmdApprove(root, positional, flags) {
  const id = positional[0];
  if (!flags.by || flags.by === true) throw new UsageError('approve requires --by <human name>; only record an approval the human gave in this conversation');
  const task = loadTask(root, id);
  const c = task.contract;
  if (!c.approval.required) throw new GuardError(`${id} (${c.profile.id}) does not require approval`);
  if (!['draft', 'approved', 'implementing', 'verifying', 'blocked'].includes(c.lifecycle.status)) throw new GuardError(`${id} is ${c.lifecycle.status}`);
  const problems = specProblems(task);
  if (problems.length) throw new GuardError(`cannot approve ${id}: the contract is incomplete`, problems);
  const d = currentDigests(task);
  c.approval.records.push({ by: flags.by, at: nowIso(), ...d, note: flags.note && flags.note !== true ? flags.note : null, kind: 'conversation' });
  if (c.lifecycle.status === 'draft') transition(task, 'approved', { reason: 'approved', at: nowIso(), by: flags.by });
  saveContract(task);
  out(flags, `${id}: approved by ${flags.by} (spec ${d.spec_digest.slice(0, 19)}…${d.plan_digest ? `, plan ${d.plan_digest.slice(0, 19)}…` : ''})\nstatus: ${c.lifecycle.status}`, { id, record: c.approval.records.at(-1), status: c.lifecycle.status });
}

function specProblems(task) {
  const problems = [];
  const knobs = task.contract.profile.knobs;
  if (!task.spec) return ['spec.md is missing'];
  const missing = missingSections(task.spec, REQUIRED_SECTIONS[knobs.spec_depth]);
  if (missing.length) problems.push(`spec.md is missing sections: ${missing.join(', ')}`);
  const acs = parseAcceptanceCriteria(task.spec);
  if (!acs.length) problems.push('spec.md has no acceptance criteria (AC-xx)');
  const empty = acs.filter((a) => !a.text);
  if (empty.length) problems.push(`acceptance criteria without text: ${empty.map((a) => a.id).join(', ')}`);
  const dups = acs.filter((a) => a.duplicate);
  if (dups.length) problems.push(`duplicate acceptance criteria ids: ${dups.map((a) => a.id).join(', ')}`);
  if (knobs.plan === 'file' && !task.plan) problems.push('plan.md is required for this profile');
  return problems;
}

function cmdStatus(root, positional, flags) {
  const [id, to] = positional;
  if (!to) throw new UsageError(`usage: status <task> <${STATUSES.join('|')}>`);
  const task = loadTask(root, id);
  const c = task.contract;
  const at = nowIso();
  const reason = flags.reason && flags.reason !== true ? flags.reason : null;
  if (to === 'implementing') {
    const a = approvalState(task);
    if (a.required && !a.valid) throw new GuardError(`${id}: approval required before implementation — ${a.reason}`);
    if (!task.spec || !parseAcceptanceCriteria(task.spec).length) throw new GuardError(`${id}: write acceptance criteria in spec.md before implementing`);
  }
  if (to === 'done') {
    requireGit(root);
    const problems = doneProblems(root, task);
    if (problems.length) throw new GuardError(`${id} cannot be done`, problems);
  }
  if (to === 'approved') throw new GuardError('use `approve <task> --by NAME` to record an approval');
  transition(task, to, { reason, at, by: flags.by && flags.by !== true ? flags.by : null });
  saveContract(task);
  out(flags, `${id}: ${c.lifecycle.history.at(-1).from} -> ${to}`, { id, status: to });
}

function doneProblems(root, task) {
  const problems = [];
  const ev = task.evidence && task.evidence.runs && task.evidence.runs[0];
  if (!ev) return ['no evidence: run verify first'];
  if (ev.result !== 'pass') problems.push(`latest verification result is ${ev.result}: ${ev.reasons.join('; ')}`);
  const cur = candidate(root);
  if (!sameCandidate(ev.candidate, cur)) problems.push('code changed after the latest verification (candidate fingerprint differs): run verify again');
  const d = currentDigests(task);
  if (ev.spec_digest !== d.spec_digest) problems.push('spec.md contract sections changed after the latest verification: run verify again');
  const a = approvalState(task);
  if (a.required && !a.valid) problems.push(`approval is not valid: ${a.reason}`);
  return problems;
}

function cmdTasks(root, flags) {
  const ids = listTaskIds(root);
  const rows = [];
  for (const id of ids) {
    const t = loadTask(root, id);
    const st = t.contract.lifecycle.status;
    if (!flags.all && TERMINAL.has(st)) continue;
    const a = approvalState(t);
    const ev = t.evidence && t.evidence.runs && t.evidence.runs[0];
    rows.push({ id, title: t.contract.identity.title, profile: t.contract.profile.id, status: st, approval: a.required ? (a.valid ? 'valid' : (a.stale ? 'stale' : 'missing')) : 'n/a', evidence: ev ? ev.result : 'none' });
  }
  const human = rows.length
    ? rows.map((r) => `${r.status.padEnd(12)} ${r.profile.padEnd(7)} ${r.id}  approval=${r.approval} evidence=${r.evidence}  — ${r.title}`).join('\n')
    : (flags.all ? 'no tasks' : 'no active tasks');
  out(flags, human, { tasks: rows });
}

// ---------------------------------------------------------------------------
// standards

function scoreStandard(s, words, files) {
  let score = 0;
  const hay = `${s.id} ${s.description}`.toLowerCase();
  for (const w of words) if (w && hay.includes(w.toLowerCase())) score += 2;
  if (s.applies_to.length && files.some((f) => s.applies_to.some((g) => globToRegExp(g).test(f)))) score += 3;
  return score;
}

function cmdStandards(root, positional, flags) {
  const sub = positional[0] || 'list';
  const ctx = loadContext(root);
  const all = loadStandards(ctx);
  if (sub === 'list') {
    const words = list(flags.query).flatMap((w) => w.split(/\s+/));
    const files = list(flags.paths);
    const rows = all.map((s) => ({ ...s, score: scoreStandard(s, words, files) }))
      .sort((a, b) => b.score - a.score || a.id.localeCompare(b.id));
    const human = rows.length
      ? rows.map((s) => `${String(s.score).padStart(2)}  ${s.id}${s.exists ? '' : '  (MISSING FILE)'}  — ${s.description}`).join('\n')
      : 'no standards indexed (packs: standards/index.yml, project: .nexum/standards/index.yml)';
    out(flags, human, { standards: rows.map(({ id, description, applies_to, score, exists: ok, path: p }) => ({ id, description, applies_to, score, exists: ok, path: path.relative(root, p) })) });
    return;
  }
  if (sub === 'inject') {
    const [, id, ...ids] = positional;
    if (!ids.length) throw new UsageError('usage: standards inject <task> <standard-id...>');
    const task = loadTask(root, id);
    const chosen = ids.map((sid) => {
      const s = all.find((x) => x.id === sid);
      if (!s) throw new UsageError(`unknown standard: ${sid} (see standards list)`);
      if (!s.exists) throw new UsageError(`standard file missing: ${path.relative(root, s.path)}`);
      return s;
    });
    const list0 = task.contract.capabilities.standards.filter((x) => !ids.includes(x.id));
    for (const s of chosen) list0.push({ id: s.id, digest: s.digest, injected_at: nowIso() });
    task.contract.capabilities.standards = list0;
    saveContract(task);
    const human = chosen.map((s) => `===== ${s.id} (${path.relative(root, s.path)}) =====\n${readText(s.path).trim()}\n`).join('\n');
    out(flags, human, { recorded: chosen.map((s) => s.id), contents: Object.fromEntries(chosen.map((s) => [s.id, readText(s.path)])) });
    return;
  }
  if (sub === 'index') {
    const missingFiles = all.filter((s) => !s.exists).map((s) => ({ id: s.id, path: path.relative(root, s.path) }));
    const unindexed = unindexedStandards(ctx).map((u) => ({ source: u.source, path: path.relative(root, u.path) }));
    const human = [
      unindexed.length ? `not in index.yml (add a one-line description):\n${unindexed.map((u) => `  ${u.path}`).join('\n')}` : 'every standard file is indexed',
      missingFiles.length ? `indexed but missing:\n${missingFiles.map((m) => `  ${m.id} -> ${m.path}`).join('\n')}` : null,
    ].filter(Boolean).join('\n');
    out(flags, human, { unindexed, missing_files: missingFiles });
    if (missingFiles.length) process.exitCode = 1;
    return;
  }
  throw new UsageError('usage: standards list|inject|index');
}

// ---------------------------------------------------------------------------
// verify

function runCommand(root, cmd) {
  const started = Date.now();
  const r = spawnSync(process.env.SHELL && !/fish$/.test(process.env.SHELL) ? process.env.SHELL : 'sh', ['-c', cmd.run], {
    cwd: root, encoding: 'utf8', maxBuffer: 64 * 1024 * 1024, timeout: (cmd.timeout_s || 1800) * 1000,
    env: { ...process.env, CI: process.env.CI || '1', FORCE_COLOR: '0' },
  });
  const output = `${r.stdout || ''}${r.stderr || ''}`;
  const tail = output.split('\n').slice(-40).join('\n').slice(-6000);
  return {
    id: cmd.id, run: cmd.run, source: cmd.source, required: cmd.required !== false,
    exit_code: r.status === null ? null : r.status, signal: r.signal || (r.error && r.error.code === 'ETIMEDOUT' ? 'TIMEOUT' : null),
    duration_ms: Date.now() - started, output_tail: tail,
  };
}

function testReferenced(root, name) {
  const r = spawnSync('git', ['grep', '-l', '-F', '--untracked', '-e', name, '--', '.', `:(exclude)${NEXUM_DIR}`], { cwd: root, encoding: 'utf8' });
  return r.status === 0 ? r.stdout.split('\n').filter(Boolean) : [];
}

function cmdVerify(root, positional, flags) {
  requireGit(root);
  const id = positional[0];
  const ctx = loadContext(root);
  const task = loadTask(root, id);
  const c = task.contract;
  if (TERMINAL.has(c.lifecycle.status)) throw new GuardError(`${id} is ${c.lifecycle.status}`);
  const evidence = task.evidence || { schema: EVIDENCE_SCHEMA, task: id, manual: {}, runs: [] };

  if (flags.manual) {
    const acId = flags.manual;
    if (!flags.note || flags.note === true || !flags.by || flags.by === true) throw new UsageError('--manual needs --note "what was checked and the outcome" and --by NAME');
    const acs = task.spec ? parseAcceptanceCriteria(task.spec) : [];
    if (!acs.some((a) => a.id === acId)) throw new UsageError(`${acId} is not an acceptance criterion in spec.md`);
    evidence.manual[acId] = { by: flags.by, at: nowIso(), note: flags.note, candidate: candidate(root) };
    writeJson(task.files.evidence, evidence);
    out(flags, `${id}: manual check recorded for ${acId} (bound to the current candidate; re-record if code changes)`, { id, manual: evidence.manual[acId] });
    return;
  }

  const reasons = [];
  const warnings = [];
  const knobs = c.profile.knobs;
  for (const p of specProblems(task)) reasons.push(p);
  const acs = task.spec ? parseAcceptanceCriteria(task.spec) : [];
  const vmap = task.spec ? parseVerificationMap(task.spec) : {};

  // commands: required ones + those referenced by the spec (+ --only filter)
  const referenced = new Set(Object.values(vmap).flat().filter((v) => v.kind === 'cmd').map((v) => v.ref));
  const unknownRefs = [...referenced].filter((r) => !ctx.commands.some((cmd) => cmd.id === r));
  for (const u of unknownRefs) reasons.push(`spec references unknown command cmd:${u} (define it in .nexum/project.yaml or a pack)`);
  const only = list(flags.only);
  let toRun = ctx.commands.filter((cmd) => cmd.required !== false || referenced.has(cmd.id));
  if (only.length) toRun = toRun.filter((cmd) => only.includes(cmd.id));
  if (!toRun.length) warnings.push('no verification commands configured or selected');

  const before = candidate(root);
  const results = toRun.map((cmd) => runCommand(root, cmd));
  const after = candidate(root);
  if (!sameCandidate(before, after)) reasons.push('the working tree changed while verification was running (commands must not modify sources); fix and re-run');
  for (const r of results) if (r.required && r.exit_code !== 0) reasons.push(`command ${r.id} failed (exit ${r.exit_code ?? r.signal})`);
  const passed = new Set(results.filter((r) => r.exit_code === 0).map((r) => r.id));
  const allRequiredPassed = results.filter((r) => r.required).every((r) => r.exit_code === 0);

  // review
  const reviewRequired = knobs.review === 'independent';
  let verdict = null;
  if (task.review) {
    const m = task.review.match(/^Verdict:\s*(\w+)/m);
    verdict = m ? m[1].toLowerCase() : null;
  }
  if (reviewRequired && verdict !== 'pass') reasons.push(`independent review required: review.md verdict is ${verdict || 'missing'}`);

  // acceptance criteria tracing
  const acResults = acs.filter((a) => !a.duplicate).map((ac) => {
    const via = vmap[ac.id] || [];
    if (!via.length) return { id: ac.id, status: 'uncovered', via: [] };
    const checks = via.map((v) => {
      if (v.kind === 'cmd') return { ...v, ok: passed.has(v.ref), detail: passed.has(v.ref) ? 'passed' : (results.some((r) => r.id === v.ref) ? 'failed' : 'not run') };
      if (v.kind === 'test') {
        const where = testReferenced(root, v.ref);
        return { ...v, ok: where.length > 0 && allRequiredPassed && results.length > 0, detail: where.length ? `found in ${where.slice(0, 3).join(', ')}` : 'test name not found in repository' };
      }
      if (v.kind === 'review') {
        // review=self has no review.md: the agent's own review covers the AC unless a
        // review.md exists and says otherwise.
        if (!reviewRequired && !verdict) return { ...v, ok: true, detail: 'self-review (review=self)' };
        return { ...v, ok: verdict === 'pass', detail: `review verdict ${verdict || 'missing'}` };
      }
      const m = evidence.manual[ac.id];
      const fresh = m && sameCandidate(m.candidate, after);
      return { ...v, ok: !!fresh, detail: m ? (fresh ? `checked by ${m.by}: ${m.note}` : 'manual record is from an older candidate') : 'no manual record (verify --manual)' };
    });
    const ok = checks.every((x) => x.ok);
    const manualOnly = checks.every((x) => x.kind === 'manual');
    if (ok && manualOnly && knobs.tests !== 'affected') warnings.push(`${ac.id} is verified only manually under tests=${knobs.tests}`);
    if (ok && checks.every((x) => x.kind === 'review') && !reviewRequired) warnings.push(`${ac.id} is covered only by the agent's self-review`);
    return { id: ac.id, status: ok ? (manualOnly ? 'manual' : 'pass') : 'fail', via: checks };
  });
  for (const a of acResults) {
    if (a.status === 'uncovered') {
      if (knobs.tests === 'affected') warnings.push(`${a.id} has no verification mapping`);
      else reasons.push(`${a.id} has no verification mapping (tests=${knobs.tests} requires every AC to be traced)`);
    } else if (a.status === 'fail') reasons.push(`${a.id} not verified: ${a.via.filter((v) => !v.ok).map((v) => `${v.kind}:${v.ref} ${v.detail}`).join('; ')}`);
  }

  // policy re-check on the real diff
  const files = changedFiles(root, c.lifecycle.base_commit);
  const matched = matchPolicies(ctx, [...new Set([...files, ...c.scope.paths])]);
  const { floor, minimumProfile } = floorFor(ctx, matched);
  const below = compareKnobs(ctx.knobs, knobs, floor);
  const levelOk = !ctx.profiles[c.profile.id] || profileLevelOk(ctx, c.profile.id, minimumProfile);
  if (!levelOk) reasons.push(`changes touch paths that require at least ${minimumProfile} (policies: ${matched.filter((p) => p.minimum_profile).map((p) => p.id).join(', ')}); raise the task profile`);
  else if (below.length) reasons.push(`knobs below policy floor: ${below.map((b) => `${b.knob}=${b.actual} < ${b.required}`).join(', ')}`);
  const inScope = (f, p) => {
    if (/[*?]/.test(p)) return globToRegExp(p).test(f);
    const base = p.replace(/\/+$/, '');
    return f === base || f.startsWith(base + '/');
  };
  const undeclared = files.filter((f) => c.scope.paths.length && !c.scope.paths.some((p) => inScope(f, p)));
  if (undeclared.length && c.scope.paths.length) warnings.push(`changed files outside declared scope: ${undeclared.slice(0, 10).join(', ')}${undeclared.length > 10 ? ' …' : ''}`);

  // approval
  const a = approvalState(task);
  if (a.required && !a.valid) reasons.push(`approval is not valid: ${a.reason}`);
  if (a.required && a.planChanged) warnings.push('plan.md steps changed after approval (recorded; no re-approval needed)');

  // standards drift
  const current = loadStandards(ctx);
  for (const s of c.capabilities.standards || []) {
    const now = current.find((x) => x.id === s.id);
    if (!now) warnings.push(`injected standard ${s.id} no longer exists`);
    else if (now.digest !== s.digest) warnings.push(`injected standard ${s.id} changed since injection; re-read it`);
  }

  const result = reasons.length ? 'fail' : 'pass';
  const run = {
    at: nowIso(), tool: TOOL_ID, result, reasons, warnings,
    candidate: after, spec_digest: currentDigests(task).spec_digest, profile: c.profile.id, knobs,
    commands: results, acceptance: acResults,
    policy: { changed_files: files, matched: matched.map((p) => p.id), floor, minimum_profile: minimumProfile },
    review: { required: reviewRequired, verdict },
    approval: { required: a.required, valid: a.valid },
  };
  evidence.runs = [run, ...(evidence.runs || [])].slice(0, 20);
  evidence.schema = EVIDENCE_SCHEMA;
  evidence.task = id;
  writeJson(task.files.evidence, evidence);
  if (c.lifecycle.status === 'implementing') { transition(task, 'verifying', { reason: 'verify run', at: nowIso() }); saveContract(task); }

  const human = [
    `${id}: ${result.toUpperCase()}  (candidate ${after.head ? after.head.slice(0, 10) : 'no-commit'}${after.dirty ? '+dirty' : ''})`,
    ...results.map((r) => `  ${r.exit_code === 0 ? 'ok  ' : 'FAIL'} cmd:${r.id}  (${r.run}, ${r.duration_ms}ms)`),
    ...acResults.map((x) => `  ${x.status.padEnd(9)} ${x.id}`),
    reviewRequired ? `  review    ${verdict || 'missing'}` : null,
    reviewRequired ? `  candidate ${formatCandidate(after)}` : null,
    ...reasons.map((r) => `  ✗ ${r}`),
    ...warnings.map((w) => `  ! ${w}`),
    result === 'pass' ? '  next: status <task> done' : null,
  ].filter(Boolean).join('\n');
  out(flags, human, { id, result, reasons, warnings, run });
  if (result !== 'pass') process.exitCode = 1;
}

// ---------------------------------------------------------------------------
// check

function cmdCheck(root, positional, flags) {
  const errors = [];
  const warnings = [];
  let ctx;
  try { ctx = loadContext(root); } catch (e) { errors.push(`config: ${e.message}`); }
  if (ctx && ctx.project) {
    const lock = loadPacksLock(root);
    for (const { ref, pack } of ctx.packs) {
      const l = lock.packs[ref.id];
      if (pack.missing) { errors.push(`pack ${ref.id}: not checked out (run packs sync)`); continue; }
      if (!l) { errors.push(`pack ${ref.id}: not in packs.lock.json (run packs sync)`); continue; }
      const actual = exists(path.join(pack.dir, '.git')) ? git(pack.dir, ['rev-parse', 'HEAD']).trim() : `local:${treeDigest(pack.dir)}`;
      if (actual !== l.commit) errors.push(`pack ${ref.id}: checkout ${actual.slice(0, 12)} differs from lock ${l.commit.slice(0, 12)} (run packs sync)`);
      if ((l.ref || null) !== (ref.ref || null)) warnings.push(`pack ${ref.id}: ref changed ${l.ref} -> ${ref.ref} (run packs sync --update)`);
    }
  }
  const ids = positional[0] ? [positional[0]] : listTaskIds(root);
  const isGit = !!findRepoRoot(root);
  for (const id of ids) {
    let task;
    try { task = loadTask(root, id); } catch (e) { errors.push(e.message); continue; }
    const c = task.contract;
    const pfx = `${id}:`;
    if (c.schema !== CONTRACT_SCHEMA) { errors.push(`${pfx} contract schema must be ${CONTRACT_SCHEMA}`); continue; }
    for (const k of ['identity', 'route', 'scope', 'profile', 'policies', 'capabilities', 'approval', 'lifecycle']) if (!(k in c)) errors.push(`${pfx} contract missing "${k}"`);
    if (c.identity && c.identity.id !== id) errors.push(`${pfx} identity.id (${c.identity.id}) does not match directory`);
    const st = c.lifecycle && c.lifecycle.status;
    if (!STATUSES.includes(st)) { errors.push(`${pfx} invalid status ${st}`); continue; }
    if (ctx) {
      try {
        for (const [k, v] of Object.entries(c.profile.knobs || {})) if (!ctx.knobs[k] || !ctx.knobs[k].includes(v)) errors.push(`${pfx} invalid knob ${k}=${v}`);
        if (!TERMINAL.has(st)) {
          const files = isGit ? changedFiles(root, c.lifecycle.base_commit) : [];
          const matched = matchPolicies(ctx, [...new Set([...files, ...c.scope.paths])]);
          const { floor, minimumProfile } = floorFor(ctx, matched);
          if (ctx.profiles[c.profile.id] && !profileLevelOk(ctx, c.profile.id, minimumProfile)) errors.push(`${pfx} profile ${c.profile.id} is below policy minimum ${minimumProfile}`);
          const below = compareKnobs(ctx.knobs, c.profile.knobs, floor);
          if (below.length) errors.push(`${pfx} knobs below policy floor: ${below.map((b) => `${b.knob}=${b.actual}<${b.required}`).join(', ')}`);
          if (c.approval.required !== (c.profile.knobs.approval === 'before_code')) errors.push(`${pfx} approval.required disagrees with knob approval=${c.profile.knobs.approval}`);
        }
        const current = loadStandards(ctx);
        for (const s of c.capabilities.standards || []) {
          const now = current.find((x) => x.id === s.id);
          if (!now) warnings.push(`${pfx} injected standard ${s.id} no longer exists`);
          else if (now.digest !== s.digest) warnings.push(`${pfx} injected standard ${s.id} changed since injection`);
        }
      } catch (e) { errors.push(`${pfx} ${e.message}`); }
    }
    const sp = specProblems(task);
    if (sp.length) (st === 'draft' || st === 'cancelled' ? warnings : errors).push(...sp.map((p) => `${pfx} ${p}`));
    const a = approvalState(task);
    if (a.required && ['approved', 'implementing', 'verifying'].includes(st) && !a.valid) errors.push(`${pfx} approval not valid while ${st}: ${a.reason}`);
    if (a.required && st === 'done' && !a.valid) warnings.push(`${pfx} contract changed after completion: ${a.reason}`);
    const ev = task.evidence && task.evidence.runs && task.evidence.runs[0];
    if (st === 'done') {
      if (!ev) errors.push(`${pfx} done without evidence`);
      else if (ev.result !== 'pass') errors.push(`${pfx} done but latest evidence is ${ev.result}`);
      const doneAt = [...c.lifecycle.history].reverse().find((h) => h.to === 'done');
      if (ev && doneAt && ev.at > doneAt.at) warnings.push(`${pfx} evidence was re-run after completion`);
    }
    if (st === 'verifying' && ev && isGit && !sameCandidate(ev.candidate, candidate(root))) warnings.push(`${pfx} code changed since the latest verification`);
    if (task.evidence && task.evidence.schema !== EVIDENCE_SCHEMA) errors.push(`${pfx} evidence schema must be ${EVIDENCE_SCHEMA}`);
  }
  const notes = (ctx && ctx.notes) || [];
  const human = [
    ...errors.map((e) => `✗ ${e}`),
    ...warnings.map((w) => `! ${w}`),
    ...notes.map((n) => `i ${n}`),
    errors.length ? `${errors.length} error(s), ${warnings.length} warning(s)` : `ok — ${ids.length} task(s) checked, ${warnings.length} warning(s)`,
  ].join('\n');
  out(flags, human, { ok: errors.length === 0, errors, warnings, notes, tasks: ids.length });
  if (errors.length) process.exitCode = 1;
}

// ---------------------------------------------------------------------------

function main(argv) {
  const { positional, flags } = parseArgs(argv);
  const cmd = positional.shift();
  if (!cmd || cmd === 'help' || flags.help) { process.stdout.write(HELP + '\n'); return; }
  const root = flags.root && flags.root !== true ? path.resolve(flags.root) : (findRepoRoot() || process.cwd());
  switch (cmd) {
    case 'setup': return cmdSetup(root, flags);
    case 'packs': return cmdPacks(root, positional[0] || 'status', flags);
    case 'resolve': return cmdResolve(root, flags);
    case 'new': return cmdNew(root, flags);
    case 'tasks': return cmdTasks(root, flags);
    case 'candidate': {
      requireGit(root);
      const snapshot = candidate(root);
      return out(flags, formatCandidate(snapshot), snapshot);
    }
    case 'profile': return cmdProfile(root, positional, flags);
    case 'approve': return cmdApprove(root, positional, flags);
    case 'status': return cmdStatus(root, positional, flags);
    case 'standards': return cmdStandards(root, positional, flags);
    case 'verify': return cmdVerify(root, positional, flags);
    case 'check': return cmdCheck(root, positional, flags);
    default: throw new UsageError(`unknown command: ${cmd}\n\n${HELP}`);
  }
}

try {
  main(process.argv.slice(2));
} catch (e) {
  if (e instanceof UsageError || e instanceof GuardError) {
    process.stderr.write(`nexum: ${e.message}\n${(e.details || []).map((d) => `  - ${d}`).join('\n')}${e.details && e.details.length ? '\n' : ''}`);
    process.exit(e instanceof GuardError ? 3 : 2);
  }
  throw e;
}
