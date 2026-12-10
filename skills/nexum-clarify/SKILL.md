---
name: nexum-clarify
description: Clarify a Nexum Spec task before its spec is written, at the depth set by the task's clarify knob (blocking, standard, deep). Use right after a task is created or when a spec has open questions that block implementation.
---

# Nexum Spec — clarify

Use the task's effective `clarify` knob and the user's request. Reuse the scope, code,
tests and must-follow rules already read for this task. Read missing context before asking
a question. Use the request, code or standards when they already settle the answer.
Reply in the user's language.

## blocking (Lite)

- Ask only questions whose answer changes what you build or how it is verified.
- At most 3 questions, in one message, each with your proposed default.
- Everything else: choose a sensible default and record it in spec.md (Scope or Open Questions).

## standard

- As above, plus confirm boundaries (what is out of scope) and the main error/edge behaviour.

## deep (Strict)

If `capabilities.practices` is `superpowers` and the `superpowers:brainstorming` skill is
available, use it for the dialogue, with these overrides that take precedence over its defaults:

- Write the outcome into this task's `spec.md` (sections Goal, Scope, Non-goals, Current State,
  Acceptance Criteria, Design & Decisions, Risks & Rollback), **not** `docs/superpowers/specs/`.
- Skip its own "user reviews the written spec" step: the only approval is the Nexum one,
  asked once after the plan is written (nexum-spec Step 3). Do not ask the user to approve twice.
- Stop after the spec; do not chain into writing-plans or implementation. Return to nexum-spec.

If Superpowers is not available (or a referenced skill no longer exists after an update),
do it yourself:

1. **Current state first.** Find the existing conventions, reusable code, and constraints;
   note them with `file:line` references.
2. Ask one blocking question at a time, with options and your recommendation. A clear
   requirement or governing standard can settle a decision without a separate question.
3. Compare 2–3 feasible approaches for the core decision, explain the trade-offs and
   recommend one. Where a standard sets the approach, cite it and explain why it applies.
4. **Cover the failure modes**: invalid input, partial failure, retries/idempotency,
   concurrency, permissions, data migration and rollback — whichever apply.
5. Confirm scope cuts explicitly: what ships now, what is deferred, what is out.

## Output

Hand over to **nexum-specify** with: decisions made, defaults assumed, remaining open
questions (non-blocking only). If a blocking question remains unanswered, keep the task in
`draft` and tell the user what you need.
