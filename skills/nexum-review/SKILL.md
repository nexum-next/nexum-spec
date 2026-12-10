---
name: nexum-review
description: Independent read-only review of a Nexum Spec task's implementation against its contract, producing review.md with a pass / fail / cannot_verify verdict. Use when a task's review knob is "independent" (Strict), or when the user asks for a review of a task.
---

# Nexum Spec — independent review

The review must be independent of the implementation context and must not modify the
working tree.

## How to run it

Capture the candidate with `nexum candidate` (the internal tool from **nexum-spec**) before
dispatching the reviewer. Pass its output with the review input and copy it into the
Candidate field. The tool computes the same HEAD and working-tree digest as Verify.
Use these two command outputs for the handshake: the reference from `candidate` when
dispatching the reviewer, and the reference from `verify` when checking the reviewed
candidate. There is no need to inspect or import the plugin's verification code.

- If the host supports subagents (e.g. Claude Code's Task tool, Codex subagents), dispatch a
  fresh reviewer with only: the task's spec.md, plan.md, injected standards, must-follow
  rules, and the diff since `lifecycle.base_commit` (`git diff <base_commit>` plus untracked
  files). Tell it to read code but never edit files.
- If `practices` is `superpowers` and `superpowers:requesting-code-review` is available, you
  may use it, but the result must still be written to this task's review.md in the format
  below.
- Without subagents, review it yourself in a separate pass: re-read the spec first, then the
  diff, as if someone else wrote it.

## What to check

1. **Spec compliance** — for each AC: implemented? tested as mapped? Anything built that the
   spec does not ask for (scope creep)? Any spec item silently dropped?
2. **Design conformance** — matches Design & Decisions and the existing conventions in
   Current State; injected standards and must-follow rules respected.
3. **Correctness risks** — error handling, edge cases, concurrency, idempotency, security,
   data migration and rollback — whichever apply.
4. **Test quality** — tests fail without the change, assert behaviour (not mocks), and match
   the AC names.

Once the reviewer is working, wait for the result after any remaining checks that
leave the candidate unchanged.

## Write review.md

```markdown
Verdict: pass            # pass | fail | cannot_verify
- Reviewer: <subagent / model / person>
- Candidate: <exact output of nexum candidate for the reviewed code>

## 规格符合性 (Spec Compliance)
## 代码质量 (Code Quality)
## 发现 (Findings)
| # | 严重度 | 位置 | 问题 | 处理 |
```

- `fail` if any finding is blocking (would cause wrong behaviour, data loss, security issue,
  or an AC not met). Fix, then review again.
- `cannot_verify` when the evidence is insufficient to judge — say what is missing. Never guess.
- Non-blocking findings may stay open with a stated disposition.

Any code change after the review requires a fresh review before the final verify.
Compare the full candidate printed by Verify with the one recorded in the review. If they
differ, review that candidate and verify again before closing.
