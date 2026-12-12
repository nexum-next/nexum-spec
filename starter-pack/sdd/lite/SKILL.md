---
name: lite
description: Lite SDD — fast single-turn workflow for standard, local, easy-to-revert changes. Half-page spec in .harness/specs/, TDD, no plan file, no approval gate, no subagent ceremony.
---

# Lite SDD

Lite keeps the high-signal part of spec-driven development and drops all ceremony: one concise half-page spec, TDD, **single turn**, no plan file, no approval pause, no git worktree or subagent orchestration. Reply in the user's language.

## 1. Scope check (one pass)

Read the request, the **Invariants** from `nexum context`, and the relevant code/tests.
- Ask only **blocking** questions whose answer changes what you build; write reasonable non-blocking assumptions into the spec.
- **Escalate only when genuinely high-risk**: if the change touches money, authentication, data migrations, persisted formats, or a matched Policy explicitly requires another SDD (e.g. `superpowers`) or `approval: before_code`, stop and suggest that stricter SDD before editing code.

## 2. Half-page spec

Write a concise spec to `.harness/specs/<YYYY-MM-DD>-<short-slug>.md` (create the directory if needed; `nexum eval` automatically registers it as a task artifact and ignores doc tweaks via `tree_ignore`):
- **Goal & Scope**: 2–3 lines + exact file paths.
- **Acceptance Criteria**: `AC-01`, `AC-02`, … written so automated tests directly prove each one.
- **Applicable Invariants**: bullet the invariants from `nexum context` that apply.
- **Steps**: 1–3 crisp implementation steps.

Half a page is enough. Do **not** create a separate plan document. Keep `.harness/specs/` and `.harness/tasks/` in the home repository as delivery metadata even when the user restricts business-code file scope.

## 3. TDD implement

Write failing automated test(s) covering each `AC-XX` (named after the AC, e.g. `AC-01 ...`), implement the minimal clean change inside scope, and run the project's tests/lint until green. If requirements shift, update the spec first.

## 4. Eval & handover

Run `<plugin>/bin/nexum eval` (or the repository's tests if running standalone) so checks and portable probes are recorded against the code tree. Stop after 3 failed fix rounds and report facts.

Summarize in a few crisp lines:
- Files changed & `.harness/specs/<slug>.md`
- Each `AC-XX` with its real test/eval result
- Any open findings or unverified parts (leave commit/push/PR to the user unless asked).
