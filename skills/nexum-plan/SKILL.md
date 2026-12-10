---
name: nexum-plan
description: Write the plan.md of a Nexum Spec task whose plan knob is "file" (typically Strict) — small AC-traced steps with tests, verification and rollback points — and prepare it for approval. Use after spec.md is complete and before implementation.
---

# Nexum Spec — plan

Only for tasks with `profile.knobs.plan = file`. Lite tasks keep 1–3 steps in spec.md's
Plan section; do not create plan.md for them.

If `capabilities.practices` is `superpowers` and `superpowers:writing-plans` is available,
you may use it with these overrides: save the plan to this task's `plan.md` (not
`docs/superpowers/plans/`), keep the step format below, and do not choose an execution mode
or start implementing — return to nexum-spec for approval. If that skill is unavailable,
write the plan yourself.

## Format

```markdown
## 步骤 (Steps)
- [ ] S1 (AC-01, AC-02): <what changes, in one line>
  - 改动: <files / functions>
  - 测试: <test names, written first when tests=tdd>
  - 验证: cmd:test
- [ ] S2 (prepares AC-03): extract a seam in <file> so AC-03 can be tested
  ...
## 回退点 (Rollback Points)
- after S2: <how to back out>
```

## Rules

- Every step references the ACs it delivers; every AC appears in at least one step.
  Preparatory steps say "prepares AC-n" instead of claiming it.
- Steps are small (minutes to an hour of agent work), ordered so the code builds and tests
  pass after each step.
- With `tests=tdd`: each behaviour step names the failing test to write first.
- For legacy code that is hard to test: add an explicit seam/refactor step before the
  behaviour step rather than skipping tests; if a check truly cannot be automated, mark the
  AC `manual:` in spec.md and say why in Design & Decisions.
- Include data migration, feature flag and rollback steps where they apply.
- After approval the plan is yours to adjust: rewording, splitting or adding steps needs no
  re-approval (verify reports it). If a change alters scope, ACs, design or risks, update
  spec.md first — that does invalidate the approval.

## Ask for approval

Summarize for the user in a few lines: scope, ACs, key decisions, the step list, risks.
When a Policy requires approval, include its ID and quote its stored reason verbatim
in the approval request, using the reason from `new` or `contract.json`.
Ask for explicit approval. After the user approves in the conversation:

```
nexum approve <task-id> --by "<user's name>"
```
