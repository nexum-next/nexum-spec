# Policy (`policy.md` + `policy.yaml`)

> **Status of `policy.yaml`: DRAFT for review.** The design (section 00, open question 3) asks
> the implementer to draft the structured format from the existing Harness task contract and
> submit it for review; execution semantics are aligned when Harness integration starts.
> Schema: [`contracts/policy.schema.json`](../contracts/policy.schema.json).

A team's Policy lives in its engineering assets next to `rules/`, `skills/` and `sdd/`:

- `policy.md` — natural language: which SDD to prefer for which kind of change, how the team
  verifies, which scenarios need extra care. The agent reads it at the start of every task.
- `policy.yaml` — the structured part of the same Policy. The plugin turns matches into **hints**
  and never blocks (D3). Nexum Coding Harness enforces the same rules: Policy floors, approval
  in Hub bound to the candidate commit, protected CI as a required check.

## Format (draft)

```yaml
kind: nexum.policy
version: 1
checks:                            # optional check registry: what a check id runs
  - id: duplicate-callback
    command: node --test test/callback.test.mjs   # run from the repository root
    repositories: ["*backend*"]    # optional: remote or repo id globs
    covers: [payments]             # optional: rule ids it provides evidence for
rules:
  - id: payments
    description: Money movement
    when:
      paths: ["src/payments/**", "src/billing/**"]   # Task Scope
      repositories: ["*backend*"]                     # optional: remote or repo id globs
    require:
      approval: before_code        # none | before_code | before_merge
      sdd: [superpowers]           # acceptable SDDs (Development Profile); superpowers runs from the host
      checks: [duplicate-callback] # check ids that must pass (Verification Obligations)
      review: independent          # self | independent
    reason: A duplicate callback must never book money twice.
```

| Field | Harness task contract group (`docs/harness-mapping.md`) | Plugin behaviour | Harness behaviour |
|---|---|---|---|
| `when.paths`, `when.repositories` | Task Scope | Shown by `discover` for its `planned_paths` before an SDD is chosen (with an `sdd_suggestion` from `require.sdd`, not recorded); matched against `prepare.planned_paths`, then against the files actually changed whenever `register`, `record`, `verify` or `resume` runs; the first match per rule and repository is recorded as a `policy.matched` event (`trigger: planned` or `changed`) and returned as a hint | Matched against the real diff of the candidate |
| `require.sdd` | Development Profile | Hint: "the team expects one of these SDDs", noting when the selected SDD is not one of them; `check` reports `policy.sdd_mismatch`; `sdd.selected` records what was chosen and why | Task returns to draft when the chosen SDD is not acceptable |
| `require.approval` | Verification Obligations (approval) | Hint: "Harness requires approval in Hub before code / before merge"; a conversation approval is recorded as `approval.recorded` only | Approval in Hub, bound to the contract version and candidate; invalid after artifacts change |
| `require.checks` | Verification Obligations | `check` reports listed checks without a passing, current `verification.completed` | Protected CI re-runs them as required checks |
| `checks[]` (registry) | Verification Obligations | `verify` with only `{id, repo_id}` runs the registered command (`command_source: registry`); a caller-given command for a registered id is recorded as `agent` and `check` reports `check.command_mismatch` | Runs the registered commands in protected CI |
| `require.review` | Verification Obligations | Hint | Independent review is required before merge |

`output.yaml` lists every matched rule under `policy` with the state of its obligations: each
required check passed on the current code, a current approval, an accepted SDD, and
`status: met` or `open`. Informational (D3); it is what Hub can aggregate as rule compliance.

Rules may name checks that the registry does not define; the agent then chooses their command
(`prepare` warns when a registry exists but misses some). An older Core rejects `checks:` as an
unknown field, so a team adopting it needs the plugin version that introduced it.

Globs: `*` matches within a path segment, `**` across segments (`**/` may match nothing), `?` one
character; paths are repository-relative with `/`.

## Open points for review

1. `require.sdd` names SDDs for now. Whether to move to abstract capabilities (e.g. "plan file",
   "independent review") that several SDDs can satisfy stays open.
2. Whether `before_merge` approvals belong in `policy.yaml` or only in Hub configuration.
3. How a project adds rules on top of the team's (the plugin currently reads only the
   engineering source's `policy.yaml`).
