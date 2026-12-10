# Team Pack Starter

Copy this directory into its own git repository, edit it, tag a version, and connect projects
to it. No Nexum Spec source change is needed. Guides: `docs/asset-guide.md` (what to write and
how) and `docs/team-pack-quick-start.md` (connect, update, CI).

```
nexum-pack.yaml          manifest: id, version, profile tuning, policy, commands   (required)
rules/*.md               must-follow rules, read at the start of every task
standards/index.yml      one-line description per standard (agents pick from this)
standards/<area>/<name>.md
skills/<name>/SKILL.md   team practices, installed for Claude Code and Codex
```

`README.md` files are never loaded as rules, standards or skills; the writing templates live
in them. A standard file that is not listed in `standards/index.yml` is never injected.

## Checklist before tagging a version

- [ ] `id` in `nexum-pack.yaml` is final (projects reference it; changing it breaks them).
- [ ] `version` bumped; tag `v<version>` matches.
- [ ] Every rule is short, non-negotiable and true for every repository using the pack.
- [ ] Every standard file is in `standards/index.yml` with a "when to use" description.
- [ ] Every skill directory has `SKILL.md` with `name` equal to the directory name and a
      `description` that says when to use it.
- [ ] Every policy has a `reason` a developer will understand when their task is raised.
- [ ] Every command is check-only (does not modify files) and exits non-zero on failure.
- [ ] Tried in one project: connect, `check` is clean, and one Lite task passes.

## Versioning

- Tag releases (`v1.0.0`, `v1.1.0`, …). Projects lock the exact commit in `.nexum/packs.lock.json`.
- Never move a published tag; publish a new one.
- Removing or renaming a standard is a breaking change for tasks in progress; prefer adding a
  new standard and marking the old one deprecated in its description first.
