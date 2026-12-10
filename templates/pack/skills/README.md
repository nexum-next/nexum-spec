# Team skills

Each subdirectory with a `SKILL.md` is installed into connected projects as
`nexum-pack--<pack-id>--<skill>` for both Claude Code (`.claude/skills`) and Codex
(`.agents/skills`). The installed skill's `name` becomes `<pack-id>-<skill>`.

A skill is a **procedure**: the steps your team follows for a kind of change (adding an API
endpoint, writing a migration, changing billing code). Facts and conventions the steps rely
on belong in standards; the skill points to them by id.

## Template — copy to `skills/<kebab-name>/SKILL.md`

```markdown
---
name: <kebab-name, equal to the directory name>
description: <What kind of change this is for, and when to use it. Agents choose skills by this sentence.>
---

# <Team> — <kind of change>

1. <Step. Reference standards by id, e.g. "see standard `<pack-id>:api/error-format`".>
2. <Step.>
3. <What must be tested, named after the ACs.>
4. <What to check before calling it done.>
```

Keep it under one screen. Do not repeat what Nexum Spec already does (routing, specs,
approval, verification); describe only what is specific to your team.
