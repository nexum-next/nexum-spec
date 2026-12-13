---
name: spec
description: Auto-routed enterprise Context (locked team invariants, risk-tiered Lite/Full method selection, matched skills) and deterministic Eval (diff-scoped probes, checks, tamper-evident delivery evidence). Use for team-governed development (按团队规约开发、注入工程规范、沉淀交付证据).
---

# Nexum Context & Eval

Nexum supplies **enterprise Context** before work and **deterministic Eval + artifact recording** before handover. Your development workflow — **native agent (Lite SDD)** or **Superpowers / team SDD (Full SDD)** — owns 100% of how you clarify, design, plan, code, test, and review. Run Core as `<plugin>/bin/nexum` (`bin\nexum.cmd` on native Windows; the plugin root is two directories above this file, and `bin/nexum` auto-fetches & SHA-256 verifies the platform binary on first run if absent). If installed standalone via `npx skills add`, fall back to `~/.nexum-spec/bin/nexum` or `nexum` on `PATH`.

Do **not** read `docs/protocol.md` or `contracts/`, and do **not** alter your native workflow or Superpowers format or add extra compliance tables. Use only these two commands:

1. **Before starting — load Context:**
   `<plugin>/bin/nexum context --paths <expected files> --query "<brief task summary>"`
   *(If the user explicitly asked for Lite or Full mode, pass `--mode lite` or `--mode full`.)*
   Read the **Invariants** and **Method** it prints (and any referenced Rule/Skill if relevant):
   - If `Method` is `native` (Lite SDD): proceed with your normal native development workflow — decide clarification, design, planning, testing, and subagents naturally without extra ceremony (do not invoke Superpowers when user-selected).
   - If `Method` is `superpowers` (Full SDD) or a team SDD: check that it is installed (if `Status: NOT installed`, inform the user how to install or confirm switching to `--mode lite`; do not fabricate `docs/superpowers/`), then follow that SDD natively without altering its format.
   - *(Optional pre-code checkpoint)* If a matched policy requires `approval: before_code` and the user explicitly approved the design before coding, record it before editing code: `<plugin>/bin/nexum eval --checkpoint --approved-by <name>`.

2. **Before handover — run Eval:**
   `<plugin>/bin/nexum eval`
   - Core automatically inherits explicit `--mode lite|full` from Context and detects `superpowers` when both Superpowers artifacts changed and the host plugin is installed (override with `--sdd native|superpowers` if needed).
   - If `.harness/config.yaml` has no `checks:` configured and you ran a project test/check command, optionally pass `--check test="<command>"` so Core records real program verification against the code tree.
   - If you produced a design/spec/plan doc outside `.harness/specs/` or `docs/superpowers/`, optionally pass `--artifact <path>`.
   - If an independent review ran, pass `--review passed|failed --note "<brief verdict>"`.
   - If the user explicitly approved the design in conversation (and no pre-code checkpoint was recorded), pass `--approved-by <name>` (recorded as informational; Hub enforces formal sign-off).
   Core runs required checks and portable probes, binds evidence to the code tree, and writes `.harness/tasks/<id>/output.yaml`.

## Ground rules

- Never fabricate unexecuted checks, approvals, reviews, or spec documents just to fill fields.
- Never edit acceptance criteria or tests to make a check pass.
- Report program results and verification coverage separately from agent impressions; never edit `.harness/tasks/` by hand.
- `.harness/` files (`.harness/specs/*.md` and `.harness/tasks/`) are delivery metadata, not business code — always keep them in the home repository even when the user restricts code-change paths; never run `nexum eval` in a throwaway copy or delete `.harness/`.
- Committing and opening PRs stay with the user unless requested.
- Explicit setup, 0.1.0 conversion, or multi-repo task orchestration use `docs/protocol.md`.
