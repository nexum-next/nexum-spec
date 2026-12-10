// Parses spec.md: sections are identified by the English key in parentheses,
// e.g. "## 验收标准 (Acceptance Criteria)" or "## Acceptance Criteria".
import { sha256 } from './util.mjs';

export const CONTRACT_SECTIONS = ['goal', 'scope', 'non-goals', 'acceptance criteria', 'design & decisions', 'risks & rollback'];

export function sectionKey(heading) {
  const m = heading.match(/\(([^)]+)\)\s*$/);
  return (m ? m[1] : heading).trim().toLowerCase();
}

export function parseSections(md) {
  const sections = {};
  const order = [];
  let current = null;
  let inFence = false;
  for (const line of md.replace(/\r\n?/g, '\n').split('\n')) {
    if (/^```/.test(line)) inFence = !inFence;
    const h = !inFence && line.match(/^##\s+(.+?)\s*$/);
    if (h) {
      current = sectionKey(h[1]);
      sections[current] = [];
      order.push(current);
      continue;
    }
    if (current) sections[current].push(line);
  }
  const out = {};
  for (const k of order) out[k] = sections[k].join('\n').trim();
  return out;
}

function normalize(text) {
  return text.replace(/<!--[\s\S]*?-->/g, '').split('\n').map((l) => l.replace(/\s+$/, '')).filter((l) => l.trim() !== '').join('\n');
}

// Digest over the contract-bearing sections only: editing notes, plan progress
// or open questions does not invalidate an approval; changing scope/AC/design does.
export function contractDigest(md) {
  const s = parseSections(md);
  const parts = CONTRACT_SECTIONS.map((k) => `## ${k}\n${normalize(s[k] || '')}`);
  return sha256(parts.join('\n\n'));
}

export function planDigest(md) {
  // Checkbox state is progress, not contract: ignore it.
  return sha256(normalize(md.replace(/^(\s*[-*]\s*)\[[ xX]\]/gm, '$1[ ]')));
}

export function parseAcceptanceCriteria(md) {
  const s = parseSections(md);
  const body = s['acceptance criteria'] || '';
  const acs = [];
  const seen = new Set();
  for (const line of body.split('\n')) {
    const m = line.match(/^\s*[-*]\s*\**(AC-\d+)\**\s*[:：.、-]?\s*(.*)$/);
    if (m) {
      if (seen.has(m[1])) acs.push({ id: m[1], text: m[2].trim(), duplicate: true });
      else acs.push({ id: m[1], text: m[2].trim() });
      seen.add(m[1]);
    }
  }
  return acs;
}

// "- AC-01: cmd:test, test:TestAC01_login" / "- AC-02 → manual: 打开设置页切换主题"
export function parseVerificationMap(md) {
  const s = parseSections(md);
  const body = s['verification'] || '';
  const map = {};
  for (const line of body.split('\n')) {
    const m = line.match(/^\s*[-*]\s*\**(AC-\d+)\**\s*(?:[:：]|->|→|=>)\s*(.*)$/);
    if (!m) continue;
    const via = [];
    let rest = m[2].trim();
    const manualIdx = rest.search(/(^|[\s,;，；])manual:/);
    let manual = null;
    if (manualIdx >= 0) {
      const start = rest.indexOf('manual:', manualIdx);
      manual = rest.slice(start + 'manual:'.length).trim();
      rest = rest.slice(0, start);
    }
    for (const tok of rest.split(/[\s,;，；]+/).filter(Boolean)) {
      const t = tok.match(/^(cmd|test|review):(.*)$/);
      if (t) via.push({ kind: t[1], ref: t[2] });
      else if (tok === 'review') via.push({ kind: 'review', ref: '' });
    }
    if (manual !== null) via.push({ kind: 'manual', ref: manual });
    map[m[1]] = (map[m[1]] || []).concat(via);
  }
  return map;
}

export function missingSections(md, required) {
  const s = parseSections(md);
  return required.filter((k) => !(k in s));
}

export const REQUIRED_SECTIONS = {
  brief: ['goal', 'scope', 'acceptance criteria', 'verification'],
  full: ['goal', 'scope', 'non-goals', 'current state', 'acceptance criteria', 'design & decisions', 'risks & rollback', 'verification'],
};
