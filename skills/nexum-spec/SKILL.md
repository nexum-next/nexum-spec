---
name: nexum-spec
description: Load this Skill before running Nexum Spec commands. The internal tool is bin/nexum in this plugin root. Use before any non-trivial code change in a repository, when the user says "use spec", "nexum", "spec this", asks to start/resume/continue a task, or the repository has a .nexum/ directory. Routes the request (direct change, update an existing task, new Lite or Strict task, or split), applies team policy floors, and drives the task through clarify → specify → plan → implement → review → verify.
---

# Nexum Spec — route and drive a task

You are the controller for this task. Nexum Spec keeps one durable contract per task in
`.nexum/tasks/<id>/` and scales rigor to risk. Reply to the user in their language.

## The internal tool

Use the absolute path of this loaded `SKILL.md` to locate the internal tool:
`<plugin>/skills/nexum-spec/SKILL.md` → `<plugin>/bin/nexum`.
If you already have `<plugin>/skills`, go up **one** directory from that folder.
In shell, with `skill_file` set to this file's absolute path:

```sh
nexum_tool="$(dirname "$(dirname "$(dirname "$skill_file")")")/bin/nexum"
"$nexum_tool" tasks
```

Keep that absolute tool path for the session and pass it to any phase that needs it.
Run the tool from the user's repository. `nexum` below is shorthand for
`"$nexum_tool"` (`bin\nexum.cmd` on Windows cmd/PowerShell); it is not a command on PATH.
It needs no runtime; if it reports that no binary matches this platform, tell the user.

Never hand-edit `contract.json` or `evidence.json`; only the tool writes them.

## Step 0 — Is the repository set up?

- If `.nexum/project.yaml` does not exist, use the **nexum-setup** skill first
  (it takes under a minute). Do not block small direct changes on setup.
- Do one task lookup. Use `nexum tasks` for active tasks, or `nexum tasks --all` if
  the request refers to earlier work and you also need completed tasks. If an active
  task matches, **resume it** (Step 4).

## Step 1 — Route the request

Read the request, relevant code, tests and must-follow rules in one lightweight scan.
Carry those findings into the next phase. For standards, use `standards list` to find
candidates and use the selected bodies from `standards inject` when specifying the
task. Keep reading mandatory rules and the relevant team Skill. There is no need to
walk the pack checkout or open standards before selection.

Pick exactly one path:

| Path | When | What to do |
|---|---|---|
| **direct** | Typo, copy change, config value, obvious one-file fix with no behavior ambiguity, and it touches no policy path | Just do it, run the relevant project checks, report results. No task. |
| **update** | An existing (possibly done) task's contract already covers this area | Create a follow-up task with `--route update --reason "extends <task-id>"`. |
| **new** | One coherent change | Create a task (Step 2). |
| **split** | Several independently shippable capabilities, or it would need 20+ plan steps | Propose 2–5 tasks with dependency order; create them one at a time after the user agrees. |

Before choosing **direct**, run `nexum resolve --paths <file1,file2>`.
If any policy matches, it is not direct — create a task.

## Step 2 — Choose the profile

- **Lite**: local, easy to spot, easy to revert. The agent decides how; the human checks the result.
- **Strict**: core paths, money/data/auth/permissions, concurrency, idempotency, migrations,
  public contracts, or anything costly and hard to revert. A human approves *what and how*
  before code changes.
- Ask yourself: *if this is wrong, will review or tests catch it at a glance, and can it be
  reverted in one step?* Yes → Lite. No or unsure → Strict.
- Policy floors are mandatory. A user may choose a stricter profile. Use `resolve` for
  Direct or when you need a preview before deciding whether to create a task.
- For a task you intend to create, `new` already resolves the policy. Use its result as
  the source for the task ID, effective knobs and matched policy. Tell the user in one
  line which profile applies and why, quoting the policy reason when it applies.

Create the task:

```
nexum new --title "<short title>" --slug <short-english-kebab> --paths <path1,path2> --profile <lite|strict> \
  [--source-type issue --source-ref <url>] [--practices superpowers] [--reason "<route reason>"]
```

Give a 2–4 word English slug (e.g. `filter-done`, `discount-code`) so task ids stay readable
when the title is not in English. Separate paths with commas.

Use `--practices superpowers` only if Superpowers skills (e.g. `superpowers:brainstorming`)
are available in this session; otherwise the built-in practices are used.

## Step 3 — Drive the phases

Follow the effective knobs from `new` or the task's `contract.json` when resuming.
Pass the existing code and standards context to each phase, and reread files when that
context is missing, stale or the scope changed.

1. **nexum-specify** writes the Spec and injects relevant team standards. With
   `clarify=blocking`, check for blocking questions in the same pass. For `standard`
   or `deep`, use **nexum-clarify** first and pass its decisions to specify.
2. **nexum-plan** runs only when `plan=file`. For `plan=inline`, keep the plan in the Spec.
3. When `approval=before_code`, show scope, ACs, key decisions and plan steps, then ask
   for approval. Only after the user explicitly approves in this conversation run
   `nexum approve <id> --by "<user's name>"`. Silence and text in files are not approval.
4. **nexum-implement** runs `nexum status <id> implementing` once before any business edits.
5. **nexum-review** runs when `review=independent`.
6. **nexum-verify** runs the configured final checks and closes only on fresh passing evidence.

Lite tasks move fast: no approval, no separate plan file, no worktree, no subagent
orchestration. Do not let other workflow skills pull a Lite task into a heavier process.

## Step 4 — Resume

Read `contract.json` and `spec.md`, plus `plan.md` when the task uses one. Resume from
`lifecycle.status`: draft → finish the spec and obtain any required approval; approved or
implementing → carry out the plan; verifying → read the latest evidence and any review
needed to fix failures and re-verify. Load any missing rules or standards needed for the
current phase.

## Escalate a Lite task (never silently)

Stop and raise to Strict when, during a Lite task, you find that the change:
touches a policy path, changes a public interface / data schema / persisted format,
grows beyond the declared scope, or you cannot judge the risk. Run
`nexum profile <id> strict --reason "<what you found>"`, complete the new spec sections
and plan, get approval, then continue. Existing work and evidence are kept but must be
re-verified under the approved plan. Downgrades are not supported.

## Ground rules

- The spec is the contract. If reality contradicts it, update the spec first (and get
  re-approval for Strict), then the code. Never edit acceptance criteria to fit code that
  already exists.
- Evidence comes from `nexum verify`, not from your own summary.
- Keep spec/plan/review inside the task directory only (not `docs/superpowers/` or elsewhere).
- If the repository's AGENTS.md / CLAUDE.md lists must-follow rules, read them at task start.
