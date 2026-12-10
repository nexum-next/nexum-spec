import fs from 'node:fs';
import path from 'node:path';
import { NEXUM_DIR } from './config.mjs';
import { contractDigest, planDigest } from './spec.mjs';
import { GuardError, UsageError, exists, git, gitBuffer, readJson, readText, sha256, writeJson } from './util.mjs';

export const CONTRACT_SCHEMA = 'nexum.task/v1';
export const EVIDENCE_SCHEMA = 'nexum.evidence/v1';
export const STATUSES = ['draft', 'approved', 'implementing', 'verifying', 'done', 'blocked', 'cancelled'];
export const TERMINAL = new Set(['done', 'cancelled']);

const TRANSITIONS = {
  draft: ['approved', 'implementing', 'blocked', 'cancelled'],
  approved: ['implementing', 'draft', 'blocked', 'cancelled'],
  implementing: ['verifying', 'draft', 'blocked', 'cancelled'],
  verifying: ['implementing', 'done', 'draft', 'blocked', 'cancelled'],
  blocked: ['draft', 'approved', 'implementing', 'verifying', 'cancelled'],
  done: [],
  cancelled: [],
};

export function tasksDir(root) { return path.join(root, NEXUM_DIR, 'tasks'); }
export function taskDir(root, id) { return path.join(tasksDir(root), id); }

export function listTaskIds(root) {
  const d = tasksDir(root);
  if (!exists(d)) return [];
  return fs.readdirSync(d, { withFileTypes: true })
    .filter((e) => e.isDirectory() && exists(path.join(d, e.name, 'contract.json')))
    .map((e) => e.name).sort();
}

export function loadTask(root, id) {
  if (!id) throw new UsageError('task id is required');
  const dir = taskDir(root, id);
  const contractPath = path.join(dir, 'contract.json');
  if (!exists(contractPath)) throw new UsageError(`no task "${id}" (expected ${path.relative(root, contractPath)})`);
  const contract = readJson(contractPath);
  const files = {
    spec: path.join(dir, 'spec.md'),
    plan: path.join(dir, 'plan.md'),
    review: path.join(dir, 'review.md'),
    evidence: path.join(dir, 'evidence.json'),
  };
  return {
    id, dir, contractPath, contract, files,
    spec: exists(files.spec) ? readText(files.spec) : null,
    plan: exists(files.plan) ? readText(files.plan) : null,
    review: exists(files.review) ? readText(files.review) : null,
    evidence: exists(files.evidence) ? readJson(files.evidence) : null,
  };
}

export function saveContract(task) {
  writeJson(task.contractPath, task.contract);
}

export function currentDigests(task) {
  return {
    spec_digest: task.spec ? contractDigest(task.spec) : null,
    plan_digest: task.plan && task.contract.profile.knobs.plan === 'file' ? planDigest(task.plan) : null,
  };
}

export function approvalState(task) {
  const a = task.contract.approval || { required: false, records: [] };
  if (!a.required) return { required: false, valid: true, stale: false };
  const last = (a.records || [])[a.records.length - 1];
  if (!last) return { required: true, valid: false, stale: false, reason: 'no approval recorded' };
  const cur = currentDigests(task);
  // Approval binds the spec's contract sections only. Plan edits after approval are the
  // agent's execution detail: they are recorded and reported, never a new human gate.
  const planChanged = (last.plan_digest || null) !== (cur.plan_digest || null);
  if (last.spec_digest !== cur.spec_digest) return { required: true, valid: false, stale: true, reason: 'changed since approval: spec.md contract sections', last, planChanged };
  return { required: true, valid: true, stale: false, last, planChanged };
}

// ---- candidate fingerprint ----------------------------------------------

const EXCLUDE = `:(exclude)${NEXUM_DIR}`;

export function headCommit(root) {
  const out = git(root, ['rev-parse', '--verify', '-q', 'HEAD'], { allowFail: true });
  return out ? out.trim() : null;
}

function untracked(root) {
  return git(root, ['ls-files', '--others', '--exclude-standard', '-z', '--', '.', EXCLUDE])
    .split('\0').filter(Boolean).sort();
}

export function candidate(root) {
  const head = headCommit(root);
  const diff = head ? gitBuffer(root, ['diff', '--binary', 'HEAD', '--', '.', EXCLUDE]) : Buffer.from('');
  const staged = head ? Buffer.from('') : gitBuffer(root, ['diff', '--binary', '--cached', '--', '.', EXCLUDE]);
  const files = untracked(root);
  const parts = [diff, staged];
  for (const f of files) {
    parts.push(Buffer.from(`\0untracked:${f}\0`));
    try { parts.push(fs.readFileSync(path.join(root, f))); } catch { /* unreadable: name only */ }
  }
  const dirty = diff.length > 0 || staged.length > 0 || files.length > 0;
  return { head, dirty, worktree_digest: sha256(Buffer.concat(parts)), untracked: files.length };
}

export function sameCandidate(a, b) {
  return !!a && !!b && a.head === b.head && a.worktree_digest === b.worktree_digest;
}

export function changedFiles(root, base) {
  let tracked;
  if (base) {
    tracked = git(root, ['diff', '--name-only', '-z', base, '--', '.', EXCLUDE]).split('\0');
  } else {
    tracked = git(root, ['ls-files', '-z', '--', '.', EXCLUDE]).split('\0');
  }
  return [...new Set([...tracked.filter(Boolean), ...untracked(root)])].sort();
}

// ---- lifecycle ----------------------------------------------------------

export function transition(task, to, { reason = null, at, by = null } = {}) {
  const from = task.contract.lifecycle.status;
  if (!STATUSES.includes(to)) throw new UsageError(`unknown status: ${to}`);
  if (from === to) return;
  if (!TRANSITIONS[from].includes(to)) throw new GuardError(`cannot move ${task.id} from ${from} to ${to}`);
  if (from === 'blocked' && to !== 'cancelled' && to !== 'draft') {
    const prev = task.contract.lifecycle.blocked_from;
    const ladder = ['draft', 'approved', 'implementing', 'verifying'];
    if (prev && ladder.indexOf(to) > ladder.indexOf(prev)) {
      throw new GuardError(`${task.id} was blocked while ${prev}; resume to ${prev} (or earlier), not ${to}`);
    }
  }
  if (to === 'blocked' && !reason) throw new GuardError('blocking a task requires --reason');
  if (to === 'blocked') task.contract.lifecycle.blocked_from = from;
  else if (from === 'blocked') delete task.contract.lifecycle.blocked_from;
  task.contract.lifecycle.status = to;
  task.contract.lifecycle.history.push({ at, from, to, reason, by });
}
