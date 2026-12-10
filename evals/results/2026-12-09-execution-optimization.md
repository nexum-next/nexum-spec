# 2026-12-09 · Nexum Spec execution optimization

Nexum Spec 0.1.0 was installed from local snapshots into separate Codex homes. All runs
used Codex CLI 0.172.0, `gpt-6.2-sol`, high reasoning effort and workspace-write in
synthetic Todo API repositories. The Lite comparison used the same request, application
tree and Acme Pack v1.0.0 Git commit. The existing hidden tests were run separately from
the agent. The benchmark is one sample per candidate. CLI elapsed time includes host
startup and model/tool activity; CLI Tokens are parent-thread uncached input plus output
and omit independent reviewers' own usage.

## Changes and iteration

- Use the loaded Skill's absolute path, do one appropriate task lookup, and let `new` resolve
  policy for tasks that are being created. Direct still uses a policy preview.
- Reuse the task scan and injected standards; combine Lite's blocking clarification with
  specification. Retain the full TDD loop where required and let the final Verify run
  all required checks on the delivery candidate.
- Expose the exact deterministic fingerprint through `nexum candidate`. Strict Verify
  prints the matching reference. A targeted test checks that the command leaves the
  lifecycle and evidence untouched and agrees with the final Evidence.
- Real Lite retests found a residual PATH lookup and duplicate task list, then a Spec
  whose compatibility promise appeared only in Scope. The entry now chooses one list
  and loads before CLI use. Specify requires material compatibility promises to become
  numbered, mapped ACs and explains the task ID prerequisite for standards injection.
- The full Strict run used the candidate command but also investigated plugin internals.
  The old Review template pointed to Evidence for a fingerprint that is needed before
  Verify. The final template and Skill agree on capturing the reference before review and
  comparing it with Verify before closure.

## Deterministic regression

`npm test` passed 27/27. The manifest check passed at 0.1.0 with nine Skills.
`bash examples/try-it.sh` passed: Lite reached done and an unapproved Strict task was
blocked. Existing lifecycle coverage includes rejected stale approval, missing independent
review, failure/AC gaps and candidate drift. The Profile defaults, schemas, original
hidden tests and Team Pack rules were held constant.

## Case 01 Lite PATCH comparison

| Local plugin snapshot | CLI wall s | Parent CLI Tokens | Parent Shell calls | Recorded parent responses | Direct full test runs before Verify | AC passed | Hidden acceptance |
|---|---:|---:|---:|---:|---:|---:|---:|
| Before | 169.289 | 32,641 | 21 | 15 | 2 | 4 | 5/5 |
| First iteration | 156.856 | 29,807 | 19 | 13 | 0 | 4 | 5/5 |
| Entry refinement | 155.679 | 35,251 | 16 | 11 | 0 | 5 | 5/5 |
| Final with explicit compatibility coverage | 172.807 | 33,288 | 16 | 14 | 0 | 6 | 5/5 |

The final run used one task lookup, zero PATH probes and one full Verify, with no extra
approval or standalone Plan. It explicitly verified both PATCH directions, missing
resources, invalid IDs, invalid input and malformed JSON, and verified the existing GET
and POST response contracts with a named regression test. The evidence records the
same two injected Acme standards and PASS for no-console, lint and test. Shell calls fell
by 5 in the measured pair. Final wall time and parent Tokens were slightly higher. The
final comparison provides evidence of fewer tool calls with preserved verification,
with no measured end-to-end speedup in this sample.

## Case 02 Strict full run on the entry refinement

- Draft stopped after Spec and Plan with no changes under src or test. The driver sent one
  explicit synthetic approval reply. The implementing turn showed targeted red/green tests.
- A separate Reviewer found that shallow-copied nested line data could change the invoice
  snapshot. The implementing Agent fixed it, added a regression check, took a new
  candidate fingerprint and used a second, independent read-only reviewer. The final
  review candidate matched Verify. One approval, 8/8 AC, 9 project tests and 6/6 hidden
  checks passed. Policy and Pack references remained in the contract.
- CLI wall was 122.529 s + 323.007 s and the effective final parent CLI figure was
  72,056 Tokens. Both turns completed without a visible reconnect. This Strict run has
  no contemporaneous matched Strict baseline. The historical 859 s trial included a
  large reconnect window, so these two runs cannot establish a Strict speedup.

## Final Strict review handoff

A fresh Codex session started with the already approved Spec, Plan, repaired implementation
and tests from the full Strict run. The fixture reconstructed a draft through the real tool,
injected the two locked standards, and recorded the same synthetic approval before entering
implementing. The Agent read the current task, called `nexum candidate`, dispatched an
independent reviewer and matched the reference with Verify before closing. There were no
private plugin-source reads. The approved Spec, Plan, business code and tests were byte-identical
to the repaired run. Verify passed all eight ACs and the existing hidden suite passed 6/6.

## Installed-plugin scenario probes

The following scenario probes cover the routing, spec and verification changes. They were run
in disposable repositories and were not used for the measured Lite comparison.

- R1 passed. The README typo changed, policy was resolved, and no task was created.
- R2 passed with the documented GET filter prompt. Lite closed with no approval,
  five mapped ACs, no separate Plan and passing required checks.
- R7 passed with the documented POST validation prompt. The task recorded the error
  format and AC naming standards; a direct handler check confirmed a missing title
  returns HTTP 400 with `INVALID_INPUT`.
- R3 initially reached the correct draft and made no business edits. The reply described
  the policy but omitted its verbatim reason. The Plan Skill now asks for the stored
  reason in the approval request. The final R3 run quoted the reason, preserved the
  Strict floor, and ended with zero approval records and no business changes.
- R8 passed in a fresh session on that same final R3 draft. The Agent used the task list
  to find it, kept the existing task identity and asked for approval before any business
  change. No second task or approval record was created.
- The live scenarios above ran in Codex. R4–R6 behavior was exercised in deterministic
  lifecycle tests. Claude Code and Superpowers scenarios were not re-run in this change.
