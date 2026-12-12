# Nexum Engineering Starter Pack

A Git template for a team's engineering assets. Nexum Spec reads it as the engineering source
of a project (`.harness/config.yaml` → `engineering.repository`); without that file, the copy
bundled with the plugin is used.

```
rules/            technical rules the code must satisfy (baseline.md is read at every task start)
skills/           professional Skills: how to do one kind of work (SKILL.md + resources)
sdd/              development methods: how one task moves forward (lite/ ships with the pack)
policy.md         natural-language Policy: which SDD for which change, verification habits
policy.yaml       structured Policy (draft format): hints in the plugin, enforced by Harness
```

## Make it yours

1. Create a new repository from this directory (or fork the published template).
2. Replace `rules/baseline.md` with your team's rules; split domain rules into separate files
   (`rules/payment.md`, `rules/api.md`) so the agent reads only what a change touches.
3. Keep `sdd/lite/` for local, easy-to-revert changes, or adapt it. For risky changes the Policy
   names `superpowers` (installed from the host's plugin marketplace, not copied here). Add your
   own SDDs as `sdd/<name>/SKILL.md`; each is a self-contained method an agent can follow. Templates and helper files go next to it.
4. Write `policy.md` in plain words. Add `policy.yaml` rules only for what Harness should
   enforce later; in the plugin they are hints. Register the commands of the checks your rules
   require under `checks:` so every task (and Harness CI) runs the same command for an id.
5. Tag releases (`v1.0.0`). Projects point `ref` at a tag to pin a version, or at a branch to
   follow it; every task records the exact commit it used.

Do not put secrets, customer data or private URLs in this repository: every task records which
commit it used, and agents read these files verbatim.
