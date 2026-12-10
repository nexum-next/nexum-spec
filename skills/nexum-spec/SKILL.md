---
name: nexum-spec
description: Run a development task with Nexum Spec — assemble the team's rules, policy and chosen SDD (Lite by default), then record artifacts, verification evidence and per-repository delivery in Git under .harness/. Use before any non-trivial code change, when the user says "use spec", "nexum", "spec this", asks to start, resume or continue a task, mentions a task id, or the repository has .harness/tasks.
---

# Nexum Spec

You run the task; Nexum Spec Core records it. Core never blocks you and never decides for the
user: it assembles inputs, records facts, and stops only when the user must choose. Reply in
the user's language.

## Calling Core

`<plugin>` is two directories above this SKILL.md. Core is `<plugin>/bin/nexum`
(`<plugin>\bin\nexum.cmd` in Windows cmd/PowerShell). Keep its absolute path for the session.
Every call takes a JSON request and prints one JSON response:

```sh
"$NEXUM" <command> --input - <<'JSON'
{ "version": 1, "cwd": "<home repository path>", ... }
JSON
```

Read `ok`. On `ok: false`, `error.code` tells you what to do: `usage`/`not_found` — fix the
request; `confirmation_required` — ask the user (below); `locked` — another session is writing
this task, wait and retry; `legacy_task` — an old Harness task, read it but never write it.
Pass `"cwd"` = the task's **home repository** in every call after `prepare`.

## 1. Start or resume

1. `discover` with `paths` = every repository directory you can see (current directory, extra
   directories the host opened, paths the user named). It returns repositories, SDD candidates,
   and existing tasks (`format: harness.legacy` = read-only).
2. If you already prepared or resumed this task **in this conversation**, keep using its open
   Run (`task_id`, `run_id`) — also after waiting for the user's answer. Otherwise, if the
   user refers to earlier work or an unfinished task matches, **resume** it (section 6).
3. Small, obvious edits (typo, copy, a config value) need no task: just do them.

## 2. Choose the scope and the SDD

- **Repositories.** Decide which repositories the change touches. One repository is the home
  repository automatically. With several, recommend one and **ask the user to confirm the home
  repository** (where the task record lives). If a repository is not open in this session, ask
  the user to add it (Codex: `--add-dir`; Claude Code: `/add-dir` or `--add-dir`).
- **SDD.** Default: `lite` (from the team's engineering source when configured, else the
  bundled Starter Pack — use the `source` that `discover` lists). Choose another SDD when the
  user asks, or when the team's `policy.md` or a Policy hint says the change deserves one;
  tell the user which and why in one line. A third-party method the host offers (for example
  Superpowers skills) is used through its own entry: `source: third_party`, `entry` = the host
  entry (e.g. `superpowers:brainstorming`), `version` only if the host shows it.
  `selected_by` is `user` when they chose, else `agent`; give a short `reason`.

## 3. Prepare

```json
{ "version": 1, "cwd": "<home>", "requirement": { "title": "...", "external_id": "REQ-142" },
  "home_repo": "<home path or id>", "repositories": [{ "path": "<home>" }, { "path": "<other>" }],
  "sdd": { "source": "engineering", "name": "lite", "selected_by": "agent", "reason": "..." },
  "planned_paths": [{ "repo_id": "backend", "path": "src/payments/callback.js" }],
  "host": { "name": "codex|claude-code", "session_id": null } }
```

Omit `repositories`/`home_repo` for a single-repository task. Do not put requirement text,
code or secrets in the request; `summary` only if the user wants it committed.

From the result, keep `task_id`, `run_id`, `artifacts_dir` and `assets`:
- read `assets.baseline` and `assets.policy_md` now; read other `assets.rules` and
  `assets.skills` when the change touches their domain;
- show every `assets.policy_hints[].message` to the user. Hints never block, but if one asks
  for an approval or another SDD, say so and let the user decide before code changes;
- open `assets.sdd.entry_path` (or `host_entry` for a third-party SDD) and **follow that SDD**.

## 4. While following the SDD

Map the SDD's steps to Core calls (all with `task_id`):

| SDD step | Core call |
|---|---|
| wrote or updated a spec, plan, design or review file | `register` `{ "artifacts": [{ "repo_id", "path", "title" }] }` (Lite: put them in `artifacts_dir`) |
| the user decided on a plan/design in this conversation | `record` `{ "type": "approval.recorded", "data": { "decision": "approved", "by": "<their name>" } }` — only a real, explicit decision; Core binds it to the artifacts' digests |
| ran a check | `verify` `{ "checks": [{ "id", "repo_id", "command" }] }` — Core runs it in that repository; or `ci` / `manual` (with `by`) / `agent` results. Never report your own impression as `passed` from a program |
| opened, updated or merged a PR, committed | `record` `{ "type": "delivery.updated", "data": { "repo_id", "status": "committed|pr_open|merged", "pr" } }` |
| a noteworthy fact (scope agreed, risk found) | `record` `{ "type": "observation.recorded", "data": { "note": "<= 500 chars" } }` |

Pass `paths` with the directories of the other repositories when they are not next to the home
repository. Verification output stays on this machine (`.harness/local/logs`); only results and
digests go into Git.

## 5. Finish

When the work stops — done, failed or abandoned — call `finalize` `{ "status": "finished" }`
(or `failed` / `abandoned`). It observes each repository and writes `output.yaml` from the
events. Then report: what changed per repository, each acceptance criterion with its evidence,
what is not verified, and the delivery status. Tell the user to commit `.harness/tasks/<id>/`
with the code (in the home repository; other repositories only commit their code).
Never hand-edit `input.yaml`, `output.yaml` or `runs/*.jsonl`.

## 6. Resume, retry, backfill

Use `resume` when you pick a task up in a new conversation, on another host or machine, after
`finalize`, or when a call says the task has no open Run. `resume`
`{ "task_id", "paths": [...], "host": {...} }` opens a new Run that keeps the earlier
ones (`retry_of`). It returns the recorded input, artifacts, verification and delivery so far,
and how each repository matches what is open now — re-read them, then continue the SDD where it
stopped. Use `"reason": "backfill"` to record a late merge after the home repository already
merged (on a branch of the home repository: `record delivery.updated`, then `finalize`, then a
PR with only the task data). To switch SDD, pass the new `sdd` to `resume`.

**`confirmation_required` (engineering source changed).** Tell the user, in plain words, that
the team's rules changed since the task started (or now come from another repository), show
both versions from `error.details`, and ask: keep the recorded version, or update. Repeat the
call with `"confirm": { "engineering": "keep" }` or `"update"`. Never choose for them.

## Ground rules

- Policy hints, `check` findings and approvals are guidance and records, not gates; enforcement
  belongs to Nexum Coding Harness. Do not present a recorded approval as a sign-off.
- Never edit acceptance criteria or tests to make verification pass without a real fix.
- If Core fails (`tool_error`), report the message; do not hand-write task files instead.
