# Design notes

Nexum Spec is not another SDD framework. It is a distribution of proven patterns, packaged as
one plugin, with a task protocol that upgrades to Nexum Coding Harness.

## Principles

1. **Rigor follows risk, not team or stack.** Two named profiles, six orthogonal knobs.
   Teams tune defaults; policy floors only raise.
2. **One controller per task.** The task contract decides the process. Other workflow skills
   are practices invoked inside a phase, never a second controller.
3. **Evidence is produced, not claimed.** Commands are run by the tool and bound to the exact
   candidate; agents write narrative, not results.
4. **Everything versioned in git.** Project config, team packs (locked by commit), tasks and
   evidence live next to the code and travel through pull requests.
5. **Deterministic where it matters, agentic everywhere else.** The internal tool only resolves
   policy, digests approved contracts, runs verification and checks state. Routing, writing,
   design and implementation stay with the agent.

## Where the ideas come from

| Pattern | Reference | In Nexum Spec |
|---|---|---|
| Request routing before any spec (including "no spec needed") | cc-sdd `kiro-discovery` | `nexum-spec` skill Step 1 |
| Profiles as bundles of orthogonal knobs, per-intent overrides | AWS AI-DLC scopes | `profiles/*.yaml`, `--override` |
| Same artifact structure, different depth | Kiro Quick Spec vs Feature Spec | `spec_depth` brief/full |
| Standards index with one-line descriptions, injected on demand | Agent OS v3 | `standards/index.yml`, `standards inject` |
| Layered presets with clear precedence | Spec Kit presets | core → packs → project |
| One repo, two native plugin manifests | Addy Osmani agent-skills | `.claude-plugin/`, `.codex-plugin/` |
| Engineering practice skills | Superpowers | optional practices for Strict |
| Spec-anchored drift discipline, AC-named tests | field experience | nexum-specify / nexum-implement rules |

## What is deliberately left out

- An execution engine, subagent orchestration, or workflow DSL — the host agent does this.
- A central service, dashboard or metrics backend — that is Nexum Coding Harness.
- Trusted approvals and enforced merge gates — Harness; Nexum Spec offers `nexum check` for CI.
- A long-lived system spec merged from task deltas — tasks keep their specs; teams promote
  durable knowledge into standards instead.
