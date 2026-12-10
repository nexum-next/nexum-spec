# Engineering case studies

Real Codex runs on `examples/todo-api` with the reference team pack `examples/team-pack-acme`.
Each case compares **native Codex** with **Nexum Spec** under the same model, prompt, code
baseline and hidden acceptance tests. Summary, numbers and caveats: [CASE-STUDIES.md](../../CASE-STUDIES.md).

| Case | What it shows |
|---|---|
| [case-01-lite-patch-todo](case-01-lite-patch-todo/README.md) | Lite: one sentence in, task closed, no human step |
| [case-02-strict-invoice-lifecycle](case-02-strict-invoice-lifecycle/README.md) | Strict: policy-driven, one plan approval, autonomous to done |
| [case-03-team-pack-discount](case-03-team-pack-discount/README.md) | Team Pack: the standard drives the design; a one-line pack change propagates without touching the plugin |
| [discount-code](discount-code/README.md) | Earlier run: the same discount request without any team standard vs with the pack |

Each arm directory holds `transcript.md` (verbatim user messages and agent final messages),
`logs/` (full sanitized `codex exec` output), `code.diff`, `hidden-acceptance.txt` and, for
Nexum Spec, `task/` (spec, plan, review, contract, evidence — unedited). `metrics.json` has the
numbers. `harness/` reproduces everything.

## Reproduce

Everything below runs locally with your own Codex login. Two levels:

**1. Re-check the archived results (2 minutes, no agent).** For each arm, rebuild the code from
the baseline and the archived diff, then run the hidden tests:

```bash
bash examples/quick-start/make-sandbox.sh /tmp/case-c01-nexum
git -C /tmp/case-c01-nexum apply "$PWD/examples/cases/case-01-lite-patch-todo/nexum/code.diff"
APP=/tmp/case-c01-nexum node --test examples/cases/harness/hidden/c01.*.test.mjs
```

(Use `c02.*` for case 02, `c03.*` for case 03, and `c03*.test.mjs` for `nexum-pack-1.1.0`.)

**2. Re-run the agents (about 30 minutes).** `harness/run.sh` builds every baseline, creates an
isolated `CODEX_HOME` per arm (reusing your Codex login), runs the same prompts and writes
logs; score them with the hidden tests as above:

```bash
CODEX_CONFIG=~/.codex/config.toml CASES_WORKDIR=/tmp/nexum-cases bash examples/cases/harness/run.sh
```

Agent output differs between runs; expect the same pass/fail picture, not the same text,
times or token counts. The harness auto-replies when the agent ends a turn with a question;
that heuristic also fires on finished turns, so count real interventions by reading
`last-N.md` (the archived numbers were counted that way).
