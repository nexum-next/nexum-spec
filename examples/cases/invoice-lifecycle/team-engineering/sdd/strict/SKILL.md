---
name: strict
description: Strict SDD — for changes where a mistake is expensive or hard to undo (money movement, authentication, data migrations, public interfaces or persisted formats). Spec and plan are decided by the user before code, every acceptance criterion is proven test-first, and someone who did not write the code reviews it before the final verification.
---

# Strict

Strict keeps Lite's one-page spec and adds what risky changes need: a plan the user decides on
before any code, a recorded failing run for every acceptance criterion, and an independent
review. It does not add ceremony beyond that: no extra documents, no repeated confirmations.
Reply in the user's language.

The Nexum entry skill tells you how each **Record** step maps to a Core call (register, record,
verify). Without Nexum, keep the same steps and report the records in your final message.

## 1. Understand

Read the request, the code it touches and its tests, `rules/baseline.md`, the domain rules for
the paths you will change, `policy.md` and every Policy hint. Look for the failure modes the
domain rules name (for payments: duplicate delivery, amounts, audit). Ask only **blocking**
questions; write everything else as an assumption. Propose splitting unrelated capabilities into
separate tasks.

## 2. Spec and plan

Copy `templates/spec.md` and `templates/plan.md` (next to this file) to the task's artifacts
directory and fill them in:

- spec: goal, scope (paths), acceptance criteria `AC-01…` that a test can prove, how each AC is
  verified, risks and how to roll the change back, what is deliberately out of scope;
- plan: small steps in order, each naming the ACs it proves and the files it touches; which
  checks run at the end (including the Policy's required checks).

**Record:** register `spec.md` and `plan.md`.

## 3. Decision before code

Show the user the spec and the plan in a few lines: what changes, the ACs, the risks, what is out
of scope, and every open question with your recommendation. **Stop.** Do not change code until
the user explicitly decides. A recorded decision is a record, not a sign-off; if the Policy asks
for an approval in Hub, say that it still has to happen there.

**Record:** the user's decision (approved, changes requested or rejected) with their name.

If the decision asks for changes, update the artifacts, register them again and ask again. If you
must change the spec or plan later (reality contradicts it), stop, tell the user what changed and
why, register the artifacts again and ask for a new decision before continuing.

## 4. Implement test-first

For each plan step: write the tests for its ACs first, named after them (`AC-01 …`), and run them
**through the recorded verification** before changing the code, so the failing run is part of the
evidence. Then change the code and run them again until they pass. A test that already passes
before the change does not prove that AC: say so, and keep it only as a regression guard.

**Record:** each run as a verification; reuse the same check id for the red and the green run.
For checks the team registered in its Policy, use the registered id so the registered command
runs.

Stay inside the scope. Unrelated clean-ups become their own task.

## 5. Independent review

The review is done by someone who did not write the code: a separate reviewer agent if the host
can start one (give it only the spec, the plan, the diff, the rules and the domain review skill,
such as `payment-review`, not your reasoning), or a person. Copy `templates/review.md` to the
artifacts directory for the findings and the verdict.

**Record:** register `review.md`; record the verdict as a verification with check id
`independent-review`: an agent result when a reviewer agent did it (say so in the note), a
manual result with the person's name when a person did. Run the domain review skills the Policy
requires (for example `payment-review`) and record them the same way. Never record your own
review as independent.

Fix the findings that block the ACs or break a rule; for the rest, ask the user. After changes,
the review covers the new diff again.

## 6. Verify

Run the project's checks and the Policy's required checks on the final code. A check passes only
on a fresh run of the final code; evidence recorded before a later code change does not count.
If a check fails, fix the code (or, after a new decision, the spec) and verify again. Stop after
three failed rounds and report what you know.

**Record:** each check as a verification.

## 7. Hand over

Summarise in a few lines: what changed (files), each AC with its red and green evidence, the
review verdict and who gave it, Policy obligations still open, what is not verified, and the
commands to run before committing. Committing, pushing and opening PRs stay with the user unless
they asked you to do it.
