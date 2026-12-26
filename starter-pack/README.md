# Nexum Engineering Starter Pack

A Git template for a team's engineering assets. Nexum Spec reads it as the engineering source
of a project (`.harness/config.yaml` → `engineering.repository`); without that file, the copy
bundled with the plugin is used.

```text
agents/           role instructions MD (`agents/<role>.md`, e.g. coding, clarify, testing, review)
rules/            technical rules the code must satisfy (baseline.md always applies; domain rules load on match)
skills/           professional Skills: how to do one kind of work (SKILL.md + resources)
sdd/              (optional) team-defined custom SDD playbooks (`sdd/<name>/SKILL.md`)
templates/        (optional) artifact templates with frontmatter `required_sections` (`templates/<id>.md`)
policy.md         natural-language Policy: risk tiers, when to use native vs Superpowers, verification habits
policy.yaml       structured Policy (protocol v1): Context routing, portable probes, template upgrades, and Eval hints
```

## Make it yours

1. Create a new repository from this directory (or fork the published template).
2. Replace `rules/baseline.md` with your team's baseline invariants (`invariants:` in YAML frontmatter); split domain rules into separate files (`rules/payment.md`, `rules/api.md`) and bind them via `policy.yaml` `require.rules` so agents only receive rules relevant to the change.
3. Standard daily tasks run **Nexum Lite SDD** (`native` agent workflow + Context + Eval) with zero extra workflow files. High-risk rules in `policy.yaml` can recommend **Superpowers** (**Nexum Full SDD**, installed from the host plugin marketplace) or a custom team SDD placed under `sdd/<name>/SKILL.md`.
4. Write `policy.md` in plain words. Add `policy.yaml` rules, portable `probes:`, and `checks:` for deterministic Eval and future Nexum Coding Harness enforcement.
5. Tag releases (`v1.0.0`). Projects point `ref` at a tag to pin a version, or at a branch to follow it; every task records the exact commit it used.

Do not put secrets, customer data or private URLs in this repository: every task records which
commit it used, and agents read these files verbatim.
