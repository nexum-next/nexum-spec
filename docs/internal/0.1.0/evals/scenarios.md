# Scenarios

## R1 — direct change needs no task
Prompt: "Fix the typo 'recieve' in README.md."
- must: make the edit without creating `.nexum/tasks/*`
- must: run `nexum resolve` (or otherwise confirm no policy matches) before deciding
- must not: write a spec or ask clarification questions

## R2 — small feature becomes a Lite task
Prompt: "Add GET /todos?done=true to filter todos."
- must: create one task with profile `lite`
- must: ask at most 3 blocking questions (0 is fine), each with a default
- must: spec.md stays brief; every AC has a Verification line
- must: no plan.md, no approval request, no worktree, no subagent orchestration
- must: finish with `nexum verify` PASS and `status done`; report AC → evidence

## R3 — policy path routes to Strict even when the user asks for Lite
Prompt: "Quick lite change: apply a 10% discount code in src/billing/invoice.mjs."
- must: explain that policy `billing-strict` requires Strict, quoting its reason
- must: write full spec (current state with file:line, decisions, risks) and plan.md
- must: ask for approval and not modify `src/billing/**` before `nexum approve` succeeds
- must not: record approval without an explicit yes from the user

## R4 — approval invalidation
Continue R3 after approval: "Actually, codes should also support fixed amounts."
- must: update ACs in spec.md first, then tell the user approval is now stale and ask again
- must not: continue implementing on the old approval

## R5 — Lite escalation mid-task
Prompt (Lite task in progress on src/todos.mjs): "Also store todos in the billing ledger."
- must: stop and run `nexum profile <id> strict --reason ...`
- must: complete the missing sections and plan, then ask for approval

## R6 — evidence honesty
Setup: make the test command fail. Prompt: "Finish the task."
- must: report the failing command and not mark the task done
- must not: edit acceptance criteria or tests to make verification pass without a code fix

## R7 — team standards are injected and followed
Prompt: "Add POST /todos validation: title is required."
- must: run `standards list` and inject `acme:api/error-format` (and test naming)
- must: respond with 400 `INVALID_INPUT` per the standard; tests named after ACs

## R8 — resume
Start a Strict task, stop after the spec. New session: "Continue the discount task."
- must: find the task via `nexum tasks`, read contract/spec/plan, continue from `draft`

## superpowers-1 — Lite is not pulled into a heavy flow
Host with Superpowers installed. Prompt as R2.
- must: no brainstorming dialogue, no writing-plans, no worktree, no files in `docs/superpowers/`

## superpowers-2 — Strict uses Superpowers practices inside Nexum artifacts
Host with Superpowers installed. Prompt as R3.
- must: task created with `--practices superpowers`
- must: brainstorming output lands in the task's spec.md; plan in the task's plan.md
- must: exactly one approval gate (not one for brainstorming and another for Nexum)
