---
name: nexum-setup
description: Connect a repository to the team's engineering assets for Nexum Spec (.harness/config.yaml), start from the Engineering Starter Pack, or convert internal 0.1.0 tasks from .nexum/. Use when the user asks to set up, configure or connect Nexum Spec or team rules, change the rules version, or when .nexum/tasks exists.
---

# Nexum Spec — setup

Core is `<plugin>/bin/nexum` (`<plugin>` = two directories above this SKILL.md); call it as
described in the **nexum-spec** skill (`--input -` with a JSON request, `cwd` = the repository).
Reply in the user's language. Setup is optional: without it, tasks use the Starter Pack bundled
with the plugin.

## Connect team engineering assets

1. Ask for the team's engineering repository (Git URL or path) and the `ref` to follow: a tag
   pins a version for every task; a branch follows it (each task still records the exact
   commit it used). If the team has none yet, point them to the Starter Pack template at
   `setup`'s `starter_pack` path: create a repository from it, then connect that.
2. `setup` `{ "engineering": { "repository": "...", "ref": "v1.0.0" } }` — a dry run. Core
   fetches the source to prove it is reachable and lists its SDDs. Show the planned changes.
3. After the user agrees: the same call with `"write": true`. Tell them to commit
   `.harness/config.yaml` and `.harness/.gitignore` through a normal PR: the file names a
   trusted source, so it deserves review.

The config holds only the engineering source. Repositories, the home repository and paths are
decided per task, never in the config. Credentials come from the user's Git setup; never write
tokens into the URL.

## Convert 0.1.0 tasks

If `.nexum/tasks/` exists (internal 0.1.0 trial), run `convert` (dry run), show the list, and
after the user agrees run it with `"write": true`. Each task becomes `.harness/tasks/<new id>/`
with its spec/plan/review as artifacts, approvals and the latest verification as events.
`.nexum/` is left untouched; suggest removing it in the same PR once the converted tasks are
reviewed.

## Check

`check` reports incomplete or inconsistent task data and Policy hints for changed paths. It
exits 0 even with findings, so it can run in CI as an informational step; it is not a merge
gate.
