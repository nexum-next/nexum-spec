---
name: full
description: Explicitly run Full SDD — inject enterprise Context before coding, follow Superpowers natively (design, approval checkpoint, plan, TDD, review), and run deterministic Eval before handover. Only invoke when the user explicitly selects full or asks for Full SDD.
---

# Nexum Full SDD (Superpowers + Context & Eval)

The user explicitly selected **Full SDD** (`superpowers`). Run Core as `<plugin>/bin/nexum` (`bin\nexum.cmd` on native Windows; plugin root is two directories above this file, or fall back to `~/.nexum-spec/bin/nexum` / `nexum` on `PATH`).

1. **Before starting — load Context in Full mode:**
   `<plugin>/bin/nexum context --mode full --paths <expected files> --query "<brief task summary>"`
   - If `Status: NOT installed` is printed, stop and show the user the Superpowers installation command (or ask if they want to switch to Lite); do **not** manually fabricate `docs/superpowers/`.
   - Otherwise, read the printed **Invariants** and any referenced Rule/Skill, then follow **Superpowers** natively (`superpowers:brainstorming` → design confirmation → plan → TDD → review) without altering its format.
   - *(Pre-code approval checkpoint)* After the user approves the design and **before** editing business code, record the approval snapshot: `<plugin>/bin/nexum eval --checkpoint --approved-by <name> --sdd superpowers --by user`.
2. **Before handover — run Eval:**
   `<plugin>/bin/nexum eval --sdd superpowers --by user`
   - Pass `--review passed|failed --note "<brief verdict>"` when an independent review ran.
   - If `.harness/config.yaml` has no `checks:` configured, optionally pass `--check test="<command>"`.

Never fabricate unexecuted checks or docs, never edit `.harness/tasks/` by hand, and leave commit/PR to the user unless requested.
