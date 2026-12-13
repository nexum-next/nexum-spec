# Nexum Spec Core protocol (v1)

Core is one Rust binary (`bin/nexum` picks the platform build). The plugin's Skills and Nexum
Coding Harness call it the same way: one subcommand per call, a JSON request in, one JSON
response out. Harness generates its TypeScript types from the JSON Schemas in
[`contracts/`](../contracts) and never imports Core source (decision D1).

## Context & Eval (SDD-first interface)

Nexum hands workflow control to the host SDD (Superpowers, Lite, or native model) and supplies
enterprise **Context** (input) and deterministic **Eval** (output):

| Command | What Core does |
|---|---|
| Global flags: `[--config <file>] [--state-dir <dir>]` | Optional Hub-agnostic overrides (also via `NEXUM_SPEC_CONFIG` / `NEXUM_SPEC_STATE_DIR`): load config from an external file and store task/anchor state outside the business repository without modifying `.harness/`. Local CLI workflows may also place a gitignored overlay at `.harness/local/managed-config.yaml`. |
| `nexum context [--paths <file>…] [--query <text>] [--diff] [--budget <tokens>]` | Stateless, read-only. Matches `policy.yaml` rules by paths and keywords, prints L0 hard invariants (from rule frontmatter `invariants:`), risk-tiered `Method (suggested)` (`lite` vs policy-required SDD), L1 reference paths, and the Eval gate checklist. Zero workflow control instructions. |
| `nexum eval [--paths <file>…] [--approved-by <name>] [--review passed\|failed --note <text>] [--markdown] [--strict]` | Runs diff-scoped portable `probes:` (default `scope: changed_lines` for `regex_forbid` — zero legacy-debt false positives) plus registered / repo-mapped checks (`.harness/config.yaml` `checks:`), auto-registers `.harness/specs/*.md` & SDD artifacts, binds evidence to the scoped code tree (honoring `tree_ignore`), updates `.harness/tasks/<id>/output.yaml`, runs Fail-closed `check`, and prints results or a PR Markdown card. `--strict` exits 1 on failures or warnings (for CI gates). |
| `nexum summary [--task <id>] [--markdown]` | Renders the PR Delivery Evidence Markdown card for the latest or named task. |
| `nexum hook session-start\|pre-tool-use\|stop [--budget <tokens>]` | Zero-dependency native host hooks (no Node.js required) with per-session rule deduplication under `.harness/local/hook-state/`. |
| `nexum assets lint [<dir>]` | Validates an engineering asset repository (`policy.yaml`, probe regexes/scopes, rule/skill references, L0 invariant budget). |
| `nexum policy explain --paths <file>… [--query <text>]` | Previews matched policies, L0 invariants, resolved checks/probes and active waivers. |

## Agent verbs

Coding agents use five short commands instead of the JSON requests below. They call the same
commands, write the same events, and print a few lines of text (`--json` prints a response
envelope instead; `nexum task help` lists the options):

| Verb | What Core does |
|---|---|
| `nexum task start "<title>" --paths <file>…` | `discover` with the planned paths, then `prepare` with the SDD the Policy suggests (else Lite, or `--sdd`). When Policy names Superpowers, Core checks the host plugin cache and selects it automatically with its version; if not found, stops with `confirmation_required` and install instructions. Prints the Policy hints, the files to read, team rules, team skills and required checks. |
| `nexum task decide approved\|changes_requested\|rejected --by <name>` | Registers new or changed artifacts (the task's `artifacts/` directory, `docs/superpowers/specs\|plans/*.md` changed in the task, `--artifact` files), then records `approval.recorded`. |
| `nexum task verify` | Runs every check the matched Policy rules require that the registry defines. `--id` with `--cmd`, `--agent-result` or `--manual-result` records one other check; `--expect fail` marks the failing run before a change in the text output. |
| `nexum task done` | Registers changed artifacts, reruns required registered checks whose tree differs from the working tree, records `delivery.updated` (`uncommitted`, `committed` or `unchanged`), `finalize`s and prints the evidence and the `check` warnings. |
| `nexum task resume --task <id>` | `resume`. |

Without `--task`, a verb works on the most recent task with an open Run in the repository of the
current directory. Multi-repository tasks, setup and conversion use the JSON protocol.

## Calling Core

```sh
bin/nexum <command> --input request.json     # request from a file
bin/nexum <command> --input - <<'JSON'        # request from stdin
{ "version": 1, "task_id": "…" }
JSON
bin/nexum <command> --json '{"version":1}'    # request inline
bin/nexum <command>                           # empty request: {}
```

`cwd` in the request (default: the process working directory) is the directory the call is
about. Every response is one JSON document on stdout (`contracts/cli/envelope.schema.json`):

```json
{ "kind": "nexum.response", "version": 1, "command": "prepare", "ok": true, "result": { … }, "warnings": [] }
{ "kind": "nexum.response", "version": 1, "command": "resume", "ok": false,
  "error": { "code": "confirmation_required", "message": "…", "details": { … } }, "warnings": [] }
```

| Exit code | Meaning | `error.code` |
|---|---|---|
| 0 | ok. `check` also exits 0 when it reports findings (D3) | — |
| 1 | tool error: git or the file system failed | `tool_error` |
| 2 | usage: invalid request, unknown task or repository | `usage`, `not_found`, `invalid_task` |
| 3 | the user must decide before Core continues (D8) | `confirmation_required` |
| 4 | another writer holds the task, or the task is a read-only legacy task | `locked`, `conflict`, `legacy_task` |

Request and result shapes: `contracts/cli/<command>.request.schema.json` and
`contracts/cli/<command>.response.schema.json`. Unknown request fields are rejected.

## Commands

| Command | Does | Writes |
|---|---|---|
| `setup` | Validate and (with `write: true`) write `.harness/config.yaml` and `.harness/.gitignore`. Resolves the engineering ref to prove the source is reachable. | config, .gitignore |
| `discover` | Git root, credential-free remote, HEAD, branch and dirty state of the current directory and every path the host/agent knows; SDD candidates; existing tasks (new format, legacy Harness, invalid). With `planned_paths`, the Policy rules they match (`policy_hints`) and the SDD those rules ask for (`sdd_suggestion`), so the SDD is chosen before `prepare`; nothing is recorded. | nothing |
| `prepare` | Create a task in the home repository: resolve the engineering ref to a commit (D5), write `input.yaml` once, open the first Run (`run.started`, `assets.resolved`, `sdd.selected`), record a `policy.matched` event per rule the planned paths match, return the asset index and Policy hints (warns when the team Policy has path rules and no `planned_paths` were given). | task dir, run file |
| `register` | Record artifacts (`artifact.registered`) with content digest and commit. | run file |
| `record` | Append `approval.recorded` (Core adds artifact digests and, per open repository, the content tree and files changed so far), `delivery.updated`, `observation.recorded`, or `session.linked` (SDD switches go through `resume`). | run file |
| `verify` | Run check commands in their repository, or accept CI / manual / agent results (`verification.completed`), each bound to the repository's candidate fingerprint and content tree (for CI: the tree of the commit CI built). A check given by `id` alone runs the command registered for it in the team's `policy.yaml` (`command_source: registry`). | run file, `local/logs` |
| `resume` | Re-read the task, match its repositories to open paths, check the engineering source (D8), and open a new Run with `retry_of`. | run file |
| `finalize` | Observe each repository (`repo.observed`), append `run.finished`, then regenerate `output.yaml` from all Run events. `rebuild: true` only regenerates. | run file, output.yaml |
| `check` | Report missing or inconsistent task data, evidence that no longer describes the task (see below) and Policy hints for the changed paths. Never blocks (D3). | nothing |
| `convert` | One-shot conversion of internal 0.1.0 `.nexum/tasks/*` into `.harness/tasks/`. | new task dirs |
| `digest` | Content digest of a file, or the 0.1.0 spec/plan digests (golden vectors). | nothing |
| `version` | Tool and protocol version. | nothing |

## Task data (`.harness/`, D2)

```
.harness/
├── config.yaml                 # optional, contracts/config.schema.json
├── .gitignore                  # /local/
├── local/                      # never committed: locks, logs of check commands
└── tasks/<task_id>/
    ├── input.yaml              # kind: nexum.task, version: 1 — written once
    ├── artifacts/              # default artifact directory (Lite)
    ├── runs/<run_id>.jsonl     # append-only events, the only source of truth (D6)
    └── output.yaml             # kind: nexum.task-output — generated by finalize
```

- A task directory with `input.yaml` and `kind: nexum.task` is read according to its `version`.
  A directory with `manifest.json` is a legacy Harness task: listed, read-only, never written.
  Anything else is reported as invalid; Core does not guess. Both formats in one directory is
  invalid.
- Task IDs are UUIDv7 unless the caller (Harness) passes one. Run IDs are `run-<UUIDv7>`,
  event IDs `evt-<UUIDv7>`; `seq` orders the events of a Run.
- One writer per task: every write takes `.harness/local/locks/<task_id>.lock` (exclusive
  create; a lock whose process is gone is taken over). Events are appended as single lines;
  `input.yaml` and `output.yaml` are written to a temporary file in the same directory and
  renamed.
- `register`, `record`, `verify` and `resume` also compare the files changed so far with the team
  Policy: the first time a rule matches in a repository, Core appends `policy.matched`
  (`trigger: changed`) and returns it in `policy_hints` and as a warning. Never blocks (D3).
- `output.yaml` is a pure function of `input.yaml` and the Run events. If two machines produced
  diverging outputs, merge both sides' `runs/*.jsonl` and run `finalize` with `rebuild: true`.

## Evidence state

Evidence is only worth as much as its match with the current task. All of this is derived and
informational (D3); Harness decides what is valid.

- **Content tree.** Candidates carry `tree`: the Git tree id of the working-tree content
  (`.harness/` excluded, `.gitignore` honoured), built in a temporary index. Unlike
  `worktree_digest` it stays the same when the same content is committed.
- **Checks.** In `output.yaml` every check has `current`: `true` when its tree equals the
  repository's latest `repo.observed` recorded after it, `false` when the code changed since,
  `null` when unknown (no later observation, or events without a tree). `verification.status`
  is `passed` only when every latest check passed and none is `current: false` (otherwise
  `partial`). `verification.assurance` is the weakest source among the checks
  (`ci` > `program` > `manual` > `agent`; `none` without checks).
- **Approvals.** Every approval lists the artifacts it was bound to and a `state`: `superseded`
  when a later decision covers the same artifacts, `artifacts_changed` when one of them was
  registered again with other content afterwards, else `current`.
- **`check` findings.** `approval.stale` (an approved state is `artifacts_changed`, or a covered
  artifact differs on disk), `verification.stale` (`current: false`, or the check's tree differs
  from the repository's working tree now: `check` compares with the code as it is, so a change
  made after the last Core call or after `finalize` is reported too; it records nothing),
  `policy.approval_missing` (no `current` approval where Policy expects one),
  `policy.approval_late` (a `before_code` rule matches files that had already changed at every
  approval), `policy.check_missing` (no passing, non-stale result of a required check),
  `policy.sdd_mismatch` (the task's SDD is not one a matched rule accepts),
  `check.command_mismatch` (a registered check ran another command),
  `output.older_format` (an `output.yaml` written by an earlier Core that only lacks these fields; run
  `finalize` with `rebuild: true`).
- **Policy obligations.** `output.yaml` `policy` lists every rule recorded as matched with the
  state of its obligations (each required check passed on the current code, a current approval,
  an accepted SDD) and `status` `met` or `open`. See [Policy](policy.md).

## Engineering assets (D5, D8)

`config.yaml` names a trusted source and an optional `ref`. `prepare` resolves the ref to a full
commit, copies that tree into the user cache (`$NEXUM_SPEC_CACHE`, else
`$XDG_CACHE_HOME/nexum-spec`, else `~/.cache/nexum-spec`) and records repository, ref and commit
in `input.yaml`. Later Runs of the same task keep that commit. `resume` stops with
`confirmation_required` when the configured repository differs from the task record, or when the
recorded ref now resolves to another commit; the caller repeats the call with
`confirm.engineering` = `keep` (stay on the recorded commit) or `update` (record
`source.confirmed` and use the new commit in the new Run). No signature checks, no allow list.

Without `config.yaml`, tasks use the Starter Pack bundled with the plugin
(`engineering.source: builtin`, identified by plugin version and tree digest).

## What goes into Git

Committed: `input.yaml`, `runs/*.jsonl`, `output.yaml`, artifacts. Events carry identities,
states, digests and references only. Not committed: command output (kept in
`.harness/local/logs`, only its digest is an event field), source code, conversations,
credentials. Remote URLs are stored without user names, passwords or tokens. The requirement is
recorded by title and external id; the optional `summary` is whatever the user agrees to commit.

## Versioning

The protocol version is the `version` field of every document (`1`). Additive, optional fields
can appear within a version; readers ignore unknown fields in Git data but Core rejects unknown
request fields. A breaking change bumps the version; Core keeps reading all earlier task
versions.
