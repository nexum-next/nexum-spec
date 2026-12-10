---
name: nexum-specify
description: Write or revise the spec.md contract of a Nexum Spec task — scope, acceptance criteria, verification mapping and (for full depth) current state, design decisions and risks — and inject relevant team standards. Use after clarification, or whenever a task's scope or acceptance criteria change.
---

# Nexum Spec — specify

Reuse the absolute internal tool path from **nexum-spec**. If this phase is invoked
directly, `<plugin>/skills/nexum-specify/SKILL.md` points to `<plugin>/bin/nexum`.
`nexum` below means running that executable (`<plugin>/bin/nexum.cmd` on Windows cmd/PowerShell).
The spec is a contract, not an essay. Write only what is known now; put unknowns in
Open Questions. Keep the section headings from the template — the tool finds sections by the
English key in parentheses, e.g. `## 验收标准 (Acceptance Criteria)`.

## 1. Reuse task context and load applicable standards

Reuse the code, existing tests, rules and decisions already read for this task. For
`clarify=blocking`, handle clarification here. Ask at most three blocking questions in one
message, each with a suggested default. A question is blocking if its answer changes scope,
expected behaviour or verification and cannot be inferred from the request, code or standards.
Record non-blocking assumptions in the Spec. An unanswered blocking question keeps the task
in draft.

```
nexum standards list --paths <scope paths> --query "<key words of the task>"
```

Pick the 0–5 standards that actually constrain this change (highest scores first, but judge
by description). Show the user the picks in one line. If the task does not exist yet, run
`nexum new` first. Pass the task ID from `new` or the existing contract as the first argument
to `inject`, followed by the selected standard IDs:

```
nexum standards inject <task-id> <standard-id> [...]
```

Use the text returned by `inject`. It includes the selected standards and records their
versions. Reuse it for implementation and handoff. Reopen a file when its content was not
provided or may have changed. If a standard conflicts with the user's request, surface the
conflict instead of silently picking.

## 2. Write spec.md at the task's `spec_depth`

**brief (Lite)** — about half a page:
- Goal: one or two sentences.
- Scope: the files/modules you expect to touch.
- Acceptance Criteria: numbered `AC-01`, `AC-02`…, each a verifiable sentence.
- Verification: one line per AC (see below).
- Plan: 1–3 steps when `plan=inline`.
- Check that the ACs cover every requested behaviour, applicable team constraints and any
  meaningful edge, failure or regression cases. Keep that coverage even for a small change.

**full (Strict)** — additionally:
- Non-goals: explicit exclusions.
- Current State: existing conventions and reusable code with `file:line` evidence.
- Design & Decisions: interfaces/data changes, invariants, and a decision table with the
  alternatives considered.
- Risks & Rollback: how it can fail, how you'd detect it, how to roll back.

## 3. Acceptance criteria that can be verified

- One behaviour per AC; prefer `WHEN <condition> THE SYSTEM SHALL <behaviour>`.
- Cover the happy path plus the edge and failure cases that matter for this change.
- Give each material compatibility promise in Scope a numbered AC and a verification
  mapping. For example, if a new route promises to preserve existing GET/POST status
  codes and response shapes, map that behaviour to a test. Reuse an existing test when
  it proves the claim; otherwise add a regression test.
- No implementation details in ACs ("uses a Redis lock") unless they are the requirement.
- Number sequentially; never renumber existing ACs after approval — append new ones.

## 4. Verification mapping

Map every AC in `## 验证方式 (Verification)`:

```
- AC-01: cmd:test, test:TestAC01_duplicate_callback_is_ignored
- AC-02: cmd:e2e
- AC-03: manual: open Settings, toggle theme, reload — theme persists
```

- `cmd:<id>` — a command id from `.nexum/project.yaml` (or a pack). It must pass.
- `test:<name>` — a test that must exist in the repository; name tests after their AC
  (`TestAC01_…`, `it("AC-01 …")`) so the trace is checkable.
- `manual:<steps>` — only for what genuinely cannot be automated; it needs a recorded
  manual check bound to the final code.
- Under `tests=ac_traced` or `tests=tdd`, every AC must have a mapping.

## 5. Revisions

If implementation reveals that the spec is wrong: update the spec first, then the code.
For tasks that require approval, changes to Goal / Scope / Non-goals / Acceptance Criteria /
Design & Decisions / Risks & Rollback invalidate the approval automatically — tell the user
what changed and ask for re-approval. Never weaken an AC to match code that already exists.
