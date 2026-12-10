---
name: nexum-standards
description: Build engineering assets for Nexum Spec — discover candidate rules, standards, skills and policies from existing code and docs, and help write them into the project or a team pack. Use when the user wants to extract or document team conventions, build or extend a team pack, turn a task's lesson into a reusable asset, or when `nexum standards index` reports unindexed files. Produces candidates and drafts only; never publishes.
---

# Nexum Spec — engineering assets

`nexum` = `node <plugin>/scripts/nexum.mjs` (two directories above this SKILL.md).
Reply in the user's language.

This skill is never a required step of a Lite or Strict task. Use it when the user asks, or
offer it in one line when a task uncovered something reusable.

## Ground rules

- **Candidates, not truth.** Existing code shows what *is*, not what is *right*. Every
  candidate cites evidence (`file:line`, doc section) and is confirmed by the user — with its
  *why* — before it is written. Present inconsistent code as a question, not a standard.
- **Drafts, not releases.** Write only files the user approved, only where they said
  (project `.nexum/…` or a team-pack checkout). Never commit, tag, push or open a pull request
  unless the user asks for that specific step.
- **Reuse first.** Before proposing anything, run `nexum standards list` and read the
  existing rules and standards; propose an edit to an existing asset over a near-duplicate.

## Which kind of asset

| If the knowledge is… | It is a… | Lives in |
|---|---|---|
| never acceptable to break, everywhere, and not inferable from code | **rule** | `rules/<name>.md` |
| one decided way to do one thing, applying to some changes | **standard** | `standards/<area>/<name>.md` + `index.yml` |
| a multi-step procedure for a kind of change | **skill** | `skills/<name>/SKILL.md` |
| "changes to these paths need at least this rigor" | **policy** | `policy:` in `nexum-pack.yaml` / `.nexum/project.yaml` |
| a check that can run as a command | **command** | `commands:` (check-only, exits non-zero on failure) |
| enforced by a linter or formatter, or true for one task only | **nothing** | leave it out |

Locations: project assets go under `.nexum/` (`rules/`, `standards/`, `policy` and
`commands` in `project.yaml`); team assets go into the team pack repository. Project-level
skills are ordinary host skills (`.claude/skills/`, `.agents/skills/`).

## Discover (from code and docs)

1. Agree the scope with the user: one area (API, data access, billing, testing, migrations…)
   and the sources (directories, docs, ADRs, incident notes, review comments).
2. Read representative code and docs. Look for patterns that are consistent, non-obvious and
   costly to get wrong; for repeated multi-step procedures; for risky paths; for checks people
   run by hand.
3. Present **at most 10** candidates in one table: kind · proposed id · one-line statement ·
   evidence · confidence (consistent / mostly / conflicting). Flag conflicts explicitly
   ("`src/a.js:12` rounds per line, `src/b.js:40` rounds once — which is right?").
4. Stop and let the user choose. Nothing is written in this step.

## Author (approved candidates only)

- **Rule** — imperative title, a few one-line bullets, a `Why:` line; under 10 lines.
- **Standard** — one topic, under 40 lines: the decision, concrete requirements, a short
  correct example (or `file:line`), "Not this: …", `Why: …`. Add the index entry with a
  description that says *when it applies*; add `applies_to` when it is path-specific.
  Run `nexum standards index` until every file is indexed.
- **Skill** — `name` equals the directory name; `description` says which kind of change it
  is for; numbered steps that reference standards by id; no repetition of Nexum Spec's own
  flow (routing, spec, approval, verify).
- **Policy** — `id`, `when.paths`, `minimum_profile` and/or `require`, and a `reason` a
  developer understands when their task is raised. Only for paths where a wrong change is
  costly; a policy on everything makes every task Strict.
- **Command** — must not modify files (`--check`, no `--fix`) and must exit non-zero on failure.

The writing templates are in the plugin's `templates/pack/` README files.

After writing: show the user the files, run `nexum check` in a connected project, and tell
them the next step they own (review, commit, tag a pack version, `packs sync --update`).

## Capture a lesson after a task

When a task revealed a reusable fact (a hidden constraint, a trap, a convention), propose it
as a candidate in one line with its evidence. Write it only after the user agrees. Lessons
for one task stay in that task's spec.

## Keep assets healthy

- Prefer updating an existing asset over adding a near-duplicate.
- Remove assets that are no longer true; stale guidance is worse than none.
- Changing a standard does not rewrite history: tasks record the version they injected and
  `nexum check` warns when it changed.
