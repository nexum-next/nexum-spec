---
name: lite
description: Explicitly run Lite SDD — keep the native agent workflow with enterprise Context injection before coding and deterministic Eval before handover, skipping Superpowers. Only invoke when the user explicitly selects lite or asks for Lite mode.
---

# Nexum Lite SDD (Native Workflow + Context & Eval)

The user explicitly selected **Lite SDD** (`native`). Keep 100% of your native coding workflow and do **not** invoke Superpowers (no forced brainstorming, plan files, worktrees, or TDD ceremony). Run Core as `<plugin>/bin/nexum` (`bin\nexum.cmd` on native Windows; plugin root is two directories above this file, or fall back to `~/.nexum-spec/bin/nexum` / `nexum` on `PATH`).

1. **Before starting — load Context in Lite mode:**
   `<plugin>/bin/nexum context --mode lite --paths <expected files> --query "<brief task summary>"`
   Read the printed **Invariants** and any matched Rule/Skill, then implement and verify naturally using your native workflow.
2. **Before handover — run Eval:**
   `<plugin>/bin/nexum eval --sdd native --by user`
   - If `.harness/config.yaml` has no `checks:` configured and you ran project tests/checks, pass `--check test="<command>"` so Core records real program verification against the code tree.
   - If you wrote a design/spec doc outside `.harness/specs/`, pass `--artifact <path>`.

Never fabricate unexecuted checks or docs, never edit `.harness/tasks/` by hand, and leave commit/PR to the user unless requested.
