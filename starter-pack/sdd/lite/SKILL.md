---
name: lite
description: Lite SDD — the default way to move one coherent, local, easy-to-revert change from request to verified code with a half-page spec. Use when the change is easy to review at a glance and can be reverted in one step.
---

# Lite

Lite keeps the useful part of spec-driven development and drops the ceremony: one short spec,
no plan file, no approval gate, no worktrees or subagent orchestration. The human reviews the
result. Reply in the user's language.

The Nexum entry skill tells you how each **Record** step below maps to a Nexum command (decide,
verify, done). If you run Lite without Nexum, keep the same steps and report the records in
your final message.

## 1. Understand (one pass)

Read the request, the code it touches and its tests, `rules/baseline.md`, and the domain rules
for the paths you will change. Ask only **blocking** questions — ones whose answer changes what
you build. Everything else becomes an assumption written in the spec. If several unrelated
capabilities are requested, propose splitting them into separate tasks.

Stop and tell the user (suggest **Superpowers**, or the team's own SDD, instead of continuing)
when the change touches money, authentication, data migrations, a public interface or persisted
format, or when a Policy hint says the team expects another SDD or an approval. Continue with
Lite only if the user decides so.

## 2. Spec

Copy `templates/spec.md` (next to this file) to the task's artifacts directory as `spec.md`
and fill it in: goal, scope (paths), acceptance criteria `AC-01…` written so a test can prove
them, how each AC is verified, the team rules that apply (each requirement: the AC that proves it, or why
it does not apply), and 1–3 plan steps. Half a page is enough.

**Record:** nothing to do; Nexum registers `spec.md` from the artifacts directory.

## 3. Implement

Write a failing test per AC first where the code is testable, then the change. Stay inside the
scope; if reality contradicts the spec, update the spec first and register it again. Name tests
after the AC they prove (`AC-01 …`).

## 4. Verify

Run the project's checks and the tests that prove each AC. A check passes only on a fresh run
of the final code.

**Record:** each check as a verification (command, CI result, or — only when automation is
impossible — a manual check with the person's name). Never record your own impression as a
passed check; use an agent-sourced result and say so.

If a check fails, fix the code (or the spec, if the spec was wrong) and verify again. Stop after
three failed rounds and report what you know.

## 5. Hand over

Summarise for the user in a few lines: what changed (files), each AC with its evidence, what is
not verified, and the commands to run before committing. Committing, pushing and opening PRs
stay with the user unless they asked you to do it.
