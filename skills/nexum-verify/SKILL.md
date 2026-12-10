---
name: nexum-verify
description: Produce delivery evidence for a Nexum Spec task by running the project's verification commands, tracing every acceptance criterion, re-checking team policy against the real diff, and then closing the task. Use when implementation is finished, before claiming anything is done, fixed or passing.
---

# Nexum Spec — verify and close

Reuse the absolute internal tool path from **nexum-spec**. If this phase is invoked
directly, `<plugin>/skills/nexum-verify/SKILL.md` points to `<plugin>/bin/nexum`.
`nexum` below means running that executable (`<plugin>/bin/nexum.cmd` on Windows cmd/PowerShell).
Completion is proven by fresh command output recorded by the tool — not by your summary.

## 1. Manual checks (only for ACs mapped `manual:`)

Perform the check (or ask the user to), then record it against the current code:

```
nexum verify <task-id> --manual AC-03 --note "what was checked and what happened" --by "<who>"
```

Manual records are bound to the code at that moment; any later code change requires
re-recording.

## 2. Run verification

Run the full command on the final candidate. It moves an implementing task to verifying
itself. Use this run for delivery evidence, including all required checks.

```
nexum verify <task-id>
```

It runs required commands plus those referenced by `cmd:` in the spec, checks that `test:`
names exist, checks manual records, the review verdict (when required), approval validity,
and whether the actual changed files trigger a policy floor above the task's profile.
Results are written to `evidence.json`, bound to the exact candidate (HEAD + working tree).

## 3. Read the result honestly

- **PASS** → run `nexum status <task-id> done`, then report the commands, AC status and
  warnings from Verify. Use its output as the summary. Read the evidence file when you
  need additional detail.
- **FAIL** → fix the causes listed (✗ lines). Typical fixes:
  - a command failed → debug the root cause (nexum-implement), re-run;
  - an AC is uncovered → add the test or mapping (nexum-specify);
  - "changes touch paths that require at least strict" → `nexum profile <id> strict --reason ...`;
  - approval not valid → the contract changed; ask the user to re-approve.
- Never mark a task done with failing, skipped or unexecuted checks. Report them as such.
- Warnings (`!`) do not block but must be mentioned: out-of-scope files, changed standards,
  manual-only ACs under stricter test knobs.

`done` is refused if code or the Spec changed after the last passing Verify. Re-review
code changes if independent review is required, then re-run Verify.

## 4. Report

Give the user a short delivery note: what changed, AC → evidence table, commands and their
results, open risks or follow-ups. Recommend committing the task directory together with the
code so reviewers see spec + evidence in the same pull request.
