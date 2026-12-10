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
rules:
  - id: payments
    description: Money movement
    when:
      paths: ["src/payments/**", "src/billing/**"]   # Task Scope
      repositories: ["*backend*"]                     # optional: remote or repo id globs
    require:
      approval: before_code        # none | before_code | before_merge
      sdd: [custom-strict]         # acceptable SDDs (Development Profile)
      checks: [duplicate-callback] # check ids that must pass (Verification Obligations)
      review: independent          # self | independent
    reason: A duplicate callback must never book money twice.
```

| Field | Harness task contract group (`docs/harness-mapping.md`) | Plugin behaviour | Harness behaviour |
|---|---|---|---|
| `when.paths`, `when.repositories` | Task Scope | Matched against `prepare.planned_paths` and the changed files `check` observes | Matched against the real diff of the candidate |
| `require.sdd` | Development Profile | Hint: "the team expects one of these SDDs"; `sdd.selected` records what was chosen and why | Task returns to draft when the chosen SDD is not acceptable |
| `require.approval` | Verification Obligations (approval) | Hint: "Harness requires approval in Hub before code / before merge"; a conversation approval is recorded as `approval.recorded` only | Approval in Hub, bound to the contract version and candidate; invalid after artifacts change |
| `require.checks` | Verification Obligations | `check` reports listed checks without a passing `verification.completed` | Protected CI re-runs them as required checks |
| `require.review` | Verification Obligations | Hint | Independent review is required before merge |

Globs: `*` matches within a path segment, `**` across segments (`**/` may match nothing), `?` one
character; paths are repository-relative with `/`.

## Open points for review

1. Whether `require.sdd` should name SDDs (as above) or abstract capabilities (e.g. "plan file",
   "independent review") that several SDDs can satisfy.
2. Whether `before_merge` approvals belong in `policy.yaml` or only in Hub configuration.
3. How a project adds rules on top of the team's (the plugin currently reads only the
   engineering source's `policy.yaml`).
