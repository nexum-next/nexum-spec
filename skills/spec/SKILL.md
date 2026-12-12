---
name: spec
description: Provide enterprise Context (locked team invariants and skills) and deterministic Eval (checks, probes, tamper-evident delivery evidence) for any SDD or native workflow.
---

# Nexum Context & Eval

Nexum supplies **enterprise Context** and **deterministic Eval**; your SDD (Superpowers, Lite, or native workflow) owns 100% of how you design, plan, code, test, and review. Run Core as `<plugin>/bin/nexum` (`bin\nexum.cmd` on native Windows); the plugin root is two directories above this file.

Do **not** read `docs/protocol.md` or `contracts/`, and do **not** alter your SDD's native format or add extra compliance tables. Use only these two commands:

1. **Before starting — load Context:**
   `<plugin>/bin/nexum context --paths <expected files> --query "<brief task summary>"`
   Read the **Invariants** it prints (and any referenced Skill if relevant). Then follow your SDD normally.
2. **Before handover — run Eval:**
   `<plugin>/bin/nexum eval` (if an independent review ran, add `--review passed|failed --note "<brief verdict>"`)
   Core runs required checks and portable probes, binds evidence to the code tree, and writes `.harness/tasks/<id>/output.yaml`.

## Review guardrail

When an independent review runs, scope it strictly to the diff, acceptance criteria, and the invariants printed by `nexum context` (at most one fix round; do not introduce unrequested abstractions).

## Ground rules

- Never edit acceptance criteria or tests to make a check pass.
- Report program results separately from agent impressions; never edit `.harness/tasks/` by hand.
- Committing and opening PRs stay with the user unless requested.
- Explicit setup, 0.1.0 conversion, or multi-repo task orchestration use `docs/protocol.md`.
