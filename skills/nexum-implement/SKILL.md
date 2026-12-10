---
name: nexum-implement
description: Implement a Nexum Spec task according to its approved contract and knobs — inline or file plan, test strategy (affected, ac_traced, tdd), debugging discipline, scope control and escalation. Use once the task is in the implementing state.
---

# Nexum Spec — implement

Reuse the absolute internal tool path from **nexum-spec**. If this phase is invoked
directly, `<plugin>/skills/nexum-implement/SKILL.md` points to `<plugin>/bin/nexum`.
`nexum` below means running that executable (`<plugin>/bin/nexum.cmd` on Windows cmd/PowerShell).

Before touching business code: `nexum status <id> implementing`. For tasks that require
approval this fails until a valid approval exists — that is intended; do not work around it.

Use the current contract, Spec, any Plan, injected standards and must-follow rules.
Reuse context read for this task. Load any missing material when resuming, and check
for changes to the contract, scope or assets before relying on older context.

## Execute

- Follow the plan in order; tick `[x]` in plan.md (or the spec's Plan section) as steps finish.
- Stay inside the declared scope. Every changed line should trace to an AC or a plan step.
- Prefer existing patterns noted in Current State over new abstractions.
- Run targeted checks while implementing and keep the red/green loop when required below.
  The final `nexum verify` runs the full configured checks on the final candidate, so a
  separate identical full run immediately before it is unnecessary.

## Tests by knob

- `affected`: run and, where reasonable, extend the tests around what you changed.
- `ac_traced`: every AC gets a test or command that proves it; name tests after the AC id.
- `tdd`: for each behaviour step, write the test first, run it and **see it fail for the
  expected reason**, then implement until it passes, then refactor. If `practices` is
  `superpowers` and `superpowers:test-driven-development` is available, use it.
  Do not write tests that pass trivially (no assertions, skipped, or asserting the mock).

## When something fails

Find the root cause before changing code: reproduce, read the actual error, form one
hypothesis, test it with the smallest change. If `superpowers:systematic-debugging` is
available and `practices` is `superpowers`, use it. After three failed fix attempts on the
same problem, stop and discuss with the user instead of piling on patches.

## Drift and escalation

- Spec turns out wrong → stop, update spec.md (nexum-specify), get re-approval if required,
  then continue. Never edit ACs to match code.
- A test or behaviour exists that the spec does not mention → decide: real requirement (add
  it to the spec) or mistake (remove it). Don't leave it implicit.
- Lite task reveals risk (policy path, public interface/schema change, scope growth, or you
  cannot judge) → `nexum profile <id> strict --reason "..."` and follow the Strict path.
- Blocked by missing access, tool or decision → `nexum status <id> blocked --reason "..."`
  and tell the user exactly what is needed.

## Finish

When the plan is complete, hand over to **nexum-review** (if `review=independent`) and then
**nexum-verify**. Do not claim completion before verify passes.
