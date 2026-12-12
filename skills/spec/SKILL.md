---
name: spec
description: Provide enterprise Context (locked team invariants, risk-tiered SDD suggestion, and skills) and deterministic Eval (diff-scoped probes, checks, tamper-evident delivery evidence) for any SDD or native workflow.
---

# Nexum Context & Eval

Nexum supplies **enterprise Context** and **deterministic Eval**; your SDD (Superpowers, Lite, or native workflow) owns 100% of how you design, plan, code, test, and review. Run Core as `<plugin>/bin/nexum` (`bin\nexum.cmd` on native Windows; the plugin root is two directories above this file, and `bin/nexum` auto-fetches & SHA-256 verifies the platform binary on first run if absent). If installed standalone via `npx skills add`, fall back to `~/.nexum-spec/bin/nexum` or `nexum` on `PATH`.

Do **not** read `docs/protocol.md` or `contracts/`, and do **not** alter your SDD's native format or add extra compliance tables. Use only these two commands:

1. **Before starting — load Context:**
   `<plugin>/bin/nexum context --paths <expected files> --query "<brief task summary>"`
   Read the **Invariants** and **Method (suggested)** it prints (and any referenced Skill if relevant):
   - If `Method (suggested)` is `lite` (standard/low-risk change), read and follow the printed Lite guide for a fast single-turn delivery — do not escalate into multi-turn brainstorming or subagent orchestration unless the user explicitly asked for it.
   - If a high-risk policy requires `superpowers` or a team SDD, follow that SDD natively without altering its format.
2. **Before handover — run Eval:**
   `<plugin>/bin/nexum eval`
   - If an independent review ran, pass `--review passed|failed --note "<brief verdict>"`.
   - If the user explicitly approved the design in conversation, pass `--approved-by <name>` (recorded as informational; Hub enforces formal sign-off).
   Core runs required checks and portable probes, binds evidence to the code tree, and writes `.harness/tasks/<id>/output.yaml`.

## Review guardrail

When an independent review runs, scope it strictly to the diff, acceptance criteria, and the invariants printed by `nexum context` (at most one fix round; do not introduce unrequested abstractions).

## Ground rules

- Never edit acceptance criteria or tests to make a check pass.
- Report program results separately from agent impressions; never edit `.harness/tasks/` by hand.
- `.harness/` files (`.harness/specs/*.md` and `.harness/tasks/`) are delivery metadata, not business code — always keep them in the home repository even when the user restricts code-change paths; never run `nexum eval` in a throwaway copy or delete `.harness/`.
- Committing and opening PRs stay with the user unless requested.
- Explicit setup, 0.1.0 conversion, or multi-repo task orchestration use `docs/protocol.md`.
