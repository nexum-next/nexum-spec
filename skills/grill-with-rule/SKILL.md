---
name: grill-with-rule
description: Turn existing engineering conventions into reviewable Nexum rules, Skills, SDDs, or Policy. Use to extract or revise reusable guidance from code, docs, tests, or review feedback.
---

# Grill with rule

Turn a team's engineering decisions into assets an agent can use in a later task.

1. **Read the evidence.** Start with the requested area, the existing team assets, and the relevant docs, ADRs, tests and code. Reuse an existing asset when it covers the same decision. Distinguish what is already agreed from what the implementation happens to do. Cite a file and line, doc section, or a stable review reference for each proposal.
2. **Resolve decisions.** Look up facts yourself. Ask only questions whose answers change the asset: which behavior is intended, when it applies, or what exception or check matters. Show conflicting evidence, give a concrete edge case and recommend an answer. Ask the dependent questions after their prerequisites are settled. Keep unresolved candidates in the discussion.
3. **Write confirmed drafts.** Show the intended paths and changes before writing. After confirmation, edit the agreed team engineering repository. Use the [asset formats](../../docs/engineering-assets.md) and write the smallest asset that captures the decision.

   | Decision | Asset |
   |---|---|
   | What the code must satisfy and when | `rules/<topic>.md` |
   | How to perform a recurring engineering procedure | `skills/<name>/SKILL.md` |
   | How a team runs a development task | `sdd/<name>/SKILL.md` |
   | When to require a method, check or review | `policy.md`, plus `policy.yaml` when a structured matcher helps |

4. **Check the handoff.** Check names, paths and references against the destination. For each changed asset, report an example task that should use it and what would prove that it did. Explain which checks you ran. Nexum resolves team assets from a Git commit, so a local draft is ready for review before it can be tested through `spec` on a connected project.

Write rules with their scope, requirement, reason and an example or verification method when useful. Use a Skill's description to say when to load it. Keep one-off task details in that task's spec. Source excerpts should be limited to what the team can share. A request to draft assets covers local review files; publishing or connecting a repository is separate.
