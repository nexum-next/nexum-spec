---
name: spec
description: Run or resume a development task with Nexum Spec, or connect a repository to team engineering assets. Use for spec-driven changes, task handover, or explicit Nexum setup.
---

# Spec

Nexum Spec records a task's decisions and evidence for the team; the selected SDD (Lite or Superpowers) decides how you work. Use it for spec-driven changes or when the user asks for a task. Run Core as `<plugin>/bin/nexum` (`bin\nexum.cmd` on native Windows); the plugin root is two directories above this file. These commands are all you need, and their output says what to read and do next.

1. **Start:** `nexum task start "<title>" --paths <files you expect to change>`. It picks the SDD from the team Policy (else Lite) and lists the Policy hints, the team rules and the required checks. Show the hints to the user. If it says the Policy expects Superpowers: pass `--sdd superpowers` when your host has the skill `superpowers:brainstorming`; otherwise tell the user how to install it and wait; if they decline, `--sdd lite --by user --reason "<why>"`.
2. **Follow the SDD.** Read what start listed. The spec (Lite's `spec.md` in the task's artifacts directory, or Superpowers' design doc) has a **Team rules** section: each rule that applies, with the AC that proves it or why it does not apply. Reviewers get the rule files, not only the spec.
3. **Decide:** when the user decides on the spec or design, `nexum task decide approved|changes_requested|rejected --by <their name>`. Artifacts are registered for you. If you later change what they approved, tell them and ask again.
4. **Verify:** `nexum task verify` runs the checks the team registered; add `--expect fail` for the failing run before a change. Another command: `--id <check> --cmd "<command>"`. A review or self-check: `--id <check> --agent-result passed|failed --note "<who, what>"` (a reviewer subagent's verdict is `--id independent-review`). A person's check: `--manual-result passed|failed --by <name>`.
5. **Done:** `nexum task done` reruns required checks the code changed under, records the delivery state and writes `output.yaml`. In your summary lead with what the tests cover, what is not verified and the risks.

In a new session, `nexum task resume --task <id>`. Multi-repository tasks, setup and conversion use the JSON protocol (`docs/protocol.md`).

## With Superpowers

Keep its flow and files. Run `start` before brainstorming, in the checkout where the code will change (if the user wants an isolated worktree, create it first). `decide` when the user approves the design doc; `verify` for the failing and passing runs and the final checks; `done` after verification-before-completion. Its finishing step (merge, PR) stays with the user.

## Ground rules

- Never edit acceptance criteria or tests to make a check pass.
- Your own impression is an agent result, never a program result.
- A recorded decision is a record, not a sign-off.
- Never write files in `.harness/tasks/` by hand.

## Set up or convert

On an explicit request: `setup` previews the team Git source and changes (apply with `write: true` after the user confirms); without one, tasks use the bundled Starter Pack. `convert` migrates internal 0.1.0 tasks the same way. `check` reports on task data.
