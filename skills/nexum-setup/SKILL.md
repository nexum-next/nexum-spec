---
name: nexum-setup
description: Set up Nexum Spec in a repository, connect team asset packs (git repos of rules, standards, skills and policy), or refresh them. Use when .nexum/project.yaml is missing, when the user asks to install/initialize/configure Nexum Spec, add or update a team pack, or when `nexum check` reports stale packs.
---

# Nexum Spec — setup and team packs

`nexum` = `node <plugin>/scripts/nexum.mjs`, where `<plugin>` is two directories above this
SKILL.md. Run it inside the user's git repository. Reply in the user's language.

## First-time setup (target: under a minute)

1. `nexum setup` — dry run. It detects verification commands (package.json scripts, go.mod,
   Cargo, pytest, Maven/Gradle, Makefile) and plans:
   - `.nexum/project.yaml` (commands, default profile, packs, policy)
   - a managed block in `AGENTS.md` and `CLAUDE.md` (created if absent; existing content is
     never rewritten — only the block between `<!-- nexum-spec:begin/end -->` changes)
   - `.gitignore` entries for pack checkouts and installed pack skills
2. Show the user the planned changes and detected commands in a few lines. Ask them to confirm
   or correct the commands (e.g. "test should be `pnpm test:unit`").
3. After they agree: `nexum setup --write`. If commands needed correction, edit
   `.nexum/project.yaml` → `commands` (each: `id`, `run`, `required`).
4. Suggest one or two policy floors only if the repository clearly has risky areas
   (payments, auth, migrations). Write them only if the user agrees:

```yaml
policy:
  - id: payments
    when: { paths: ["src/payments/**"] }
    minimum_profile: strict
    reason: Money movement must be approved before code changes.
```

5. Tell the user they are ready: "describe a change and I'll route it". Ask them to commit the
   setup files first (or offer to commit them): uncommitted setup files show up as
   out-of-scope changes in the first task's verification.

Do not commit on the user's behalf unless asked. Recommend committing `.nexum/project.yaml`,
`.nexum/packs.lock.json` and the instruction files so the whole team shares them.

## Connecting a team pack

A pack is a git repository with `nexum-pack.yaml` at its root (see the pack template in the
plugin's `templates/pack/`). To connect one:

1. Add it to `.nexum/project.yaml`:

```yaml
packs:
  - id: acme-backend            # must equal the id in the pack's nexum-pack.yaml
    source: git@github.com:acme/nexum-pack-backend.git   # or a local path for trials
    ref: v1.2.0                 # tag or branch; the resolved commit is locked
```

2. `nexum packs sync` — clones/checks out each pack at the locked commit (or resolves `ref`
   the first time), writes `.nexum/packs.lock.json`, and installs the pack's skills into
   `.claude/skills/` and `.agents/skills/` as `nexum-pack--<pack>--<skill>`.
   Credentials are the user's own git credentials; never ask for or store tokens.
3. `nexum setup --write` again to refresh the managed block's list of must-follow rules.
4. `nexum check` to confirm everything resolves. Tell the user to restart the agent session
   if new pack skills were installed.

Updating a pack: change `ref` (or keep it) and run `nexum packs sync --update`. Running tasks
keep the pack versions recorded in their contracts; `nexum check` warns when an injected
standard changed since it was injected.

## Layering rules (explain when asked)

- Order: plugin core → packs (in listed order) → project. Later layers may tune profile
  defaults (what "lite"/"strict" mean here).
- Policy floors from every layer always apply and can only raise rigor. A project cannot
  remove or lower a pack's policy.
- Commands from packs and the project are merged; ids must be unique.
