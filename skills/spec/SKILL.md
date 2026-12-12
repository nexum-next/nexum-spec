---
name: spec
description: Run or resume a development task with Nexum Spec, or connect a repository to team engineering assets. Use for spec-driven changes, task handover, or explicit Nexum setup.
---

# Spec

Nexum Spec records a task's decisions and evidence for the team; the selected SDD (Lite or Superpowers) decides how you work. Run Core as `<plugin>/bin/nexum` (`bin\nexum.cmd` on native Windows); the plugin root is two directories above this file.

For single-repo tasks, use **only** the four verbs below (`start`, `decide`, `verify`, `done`). Do **not** read `docs/protocol.md` or `contracts/`, do **not** call `register` or `check` by hand, and do **not** call `resume` when continuing the same session.

1. **Start:** `nexum task start "<title>" --paths <files you expect to change>`. It picks Lite or installed Superpowers from the team Policy and lists the Policy hints, rules, team skills and required checks. Show the hints to the user. If it exits 3 (Superpowers not found in the host), tell the user how to install it and wait; if they decline, run `--sdd lite --by user --reason "<why>"`.
2. **Follow the SDD.** Read the rules and team skills `start` listed. The spec (Lite's `spec.md` in the task's artifacts directory, or Superpowers' design doc) needs a **Team rules** section mapping each applicable rule to the AC that proves it or why it does not apply. Reviewers get the rule files, not only the spec. Ask the user to confirm the design directly — `decide` registers it for you.
3. **Decide:** after the user decides on the spec or design, `nexum task decide approved|changes_requested|rejected --by <name>`. Artifacts are registered automatically. If you later change what they approved, ask again.
4. **Verify:** run local tests and lint directly during TDD iterations. Call Core only for Policy evidence milestones:
   - First failing test before code: `nexum task verify --expect fail --id <test-check>`
   - Independent review verdict (after all code and plan edits are finished, so the tree stays fresh): `nexum task verify --id independent-review --agent-result passed|failed --note "<who, what>"`
   - Only if Policy requires an unregistered check: `--id <check> --cmd "<command>"` or `--manual-result passed|failed --by <name>`.
5. **Done:** after all file edits (including plan checkboxes) are complete, run `nexum task done`. It registers final artifacts, reruns every required registered check on the current code, records the delivery state and writes `output.yaml`. Lead your summary with what the tests cover, what is not verified and the risks.

## With Superpowers

Keep its flow and files. Run `start` before brainstorming in the checkout where code will change; `decide` after design approval; `verify --expect fail --id <test-check>` once for the failing test before code; `verify --id independent-review` after review; `done` after verification-before-completion. Committing and PRs stay with the user.

## Ground rules

- Never edit acceptance criteria or tests to make a check pass.
- Your own impression is an agent result, never a program result.
- A recorded decision is a record, not a sign-off.
- Never write files in `.harness/tasks/` by hand.

## Other operations

Only in a brand-new session or machine: `nexum task resume --task <id>`. Multi-repository tasks, explicit `setup` and 0.1.0 `convert` use the JSON protocol (`docs/protocol.md`).
