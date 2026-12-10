// Release check: manifests agree on name/version and every skill has valid frontmatter.
import fs from 'node:fs';
import path from 'node:path';

const root = path.resolve(path.dirname(new URL(import.meta.url).pathname), '..', '..');
const read = (p) => JSON.parse(fs.readFileSync(path.join(root, p), 'utf8'));
const errors = [];
const pkg = read('package.json');
const manifests = {
  '.claude-plugin/plugin.json': read('.claude-plugin/plugin.json'),
  '.codex-plugin/plugin.json': read('.codex-plugin/plugin.json'),
};
for (const [p, m] of Object.entries(manifests)) {
  if (m.name !== 'nexum-spec') errors.push(`${p}: name must be nexum-spec`);
  if (m.version !== pkg.version) errors.push(`${p}: version ${m.version} != package.json ${pkg.version}`);
}
const cargo = fs.readFileSync(path.join(root, 'cli', 'Cargo.toml'), 'utf8').match(/^version\s*=\s*"([^"]+)"/m);
if (!cargo || cargo[1] !== pkg.version) errors.push(`cli/Cargo.toml: version ${cargo && cargo[1]} != package.json ${pkg.version}`);
const launcher = path.join(root, 'bin', 'nexum');
if (!fs.existsSync(launcher) || !(fs.statSync(launcher).mode & 0o111)) errors.push('bin/nexum: launcher missing or not executable');
for (const p of ['.claude-plugin/marketplace.json', '.agents/plugins/marketplace.json']) {
  const m = read(p);
  for (const pl of m.plugins) if (pl.version !== pkg.version) errors.push(`${p}: plugin version ${pl.version} != ${pkg.version}`);
}
const skillsDir = path.join(root, 'skills');
for (const d of fs.readdirSync(skillsDir)) {
  const f = path.join(skillsDir, d, 'SKILL.md');
  if (!fs.existsSync(f)) { errors.push(`skills/${d}: missing SKILL.md`); continue; }
  const text = fs.readFileSync(f, 'utf8');
  const fm = text.match(/^---\n([\s\S]*?)\n---\n/);
  if (!fm) { errors.push(`skills/${d}: missing frontmatter`); continue; }
  const name = (fm[1].match(/^name:\s*(.+)$/m) || [])[1];
  const desc = (fm[1].match(/^description:\s*(.+)$/m) || [])[1];
  if (name !== d) errors.push(`skills/${d}: frontmatter name "${name}" must equal directory name`);
  if (!desc || desc.length < 40) errors.push(`skills/${d}: description too short`);
  if (desc && desc.length > 1024) errors.push(`skills/${d}: description longer than 1024 chars`);
}
if (errors.length) { console.error(errors.map((e) => `✗ ${e}`).join('\n')); process.exit(1); }
console.log(`ok — manifests at ${pkg.version}, ${fs.readdirSync(skillsDir).length} skills`);
