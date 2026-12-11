# Nexum Spec and Nexum Coding Harness

Nexum Spec guides and records; Nexum Coding Harness enforces (D3). Both use the same Core binary
and the same task data, so a team that turns on Harness keeps every task as it is.

## Shared

| Concept | Nexum Spec (plugin) | Harness |
|---|---|---|
| Core | `bin/nexum`, called by the Skills | Same binary, called as a subprocess; TypeScript types generated from `contracts/` |
| Task data | `.harness/tasks/<id>/` (`input.yaml` kind `nexum.task` v1, `runs/*.jsonl`, `output.yaml`) | Same directory and files (D2); Hub imports them from Git |
| Legacy tasks | `manifest.json` tasks are listed and never written | Keeps generating and reading its legacy format in this phase |
| Engineering assets | trusted source in `.harness/config.yaml`; commit recorded per task (D5, D8) | Same sources, published as Space configuration releases |
| Source of truth | Run events (D6) | Same; `output.yaml` is rebuilt from events on import |

## Task contract groups

| Harness Task Contract group | Where it is in the task data |
|---|---|
| Identity & Provenance | `input.yaml` `task_id`, `requirement.external_id`, `engineering.{repository,commit}`; `run.started.host`, `input_digest` |
| Task Scope | `input.yaml` `home_repo`, `repositories[]` (remote, base commit); `repo.observed`; changed paths |
| Development Profile | `input.yaml` `sdd`; `sdd.selected` events (source, version, chooser, reason) |
| Effective Policies | `policy.yaml` in the engineering assets at the recorded commit ([draft format](policy.md)); `policy.matched` events (rule, repository, planned or changed paths); `output.yaml` `policy` (obligations met or open) |
| Engineering Capabilities | `assets.resolved` (rules, skills, policy digest) |
| Verification Obligations | `verification.completed` events (check id, source program/ci/manual/agent, result, candidate with content tree, `command_source` registry/agent; registered commands in `policy.yaml` `checks:`); `output.yaml` per check `current` and `verification.assurance` |
| Approvals | `approval.recorded` events (decision, person, artifact digests, code state at the decision): informational; `output.yaml` per approval `state` |
| Delivery | `delivery.updated` and `repo.observed` events; per repository in `output.yaml` |

## What Harness adds

- **Policy floors**: evaluates `policy.yaml` against the real diff; a task needing a stricter
  SDD or an approval goes back to draft.
- **Approvals in Hub**: bound to the contract version and candidate commit; any change to the
  artifacts or the candidate invalidates them. Conversation approvals recorded by the plugin
  are shown as context, never trusted as sign-off.
- **Protected CI and merge gates**: required checks re-run in CI; "approval ≠ merge".

## Calling Core from Harness

Harness passes the task identity, the allowed repositories and the run parameters in the
request (`prepare` with `task_id` and `host: {name: "harness"}`, `resume`, `verify` with `ci`
results, `finalize`), and reads the versioned JSON responses (`contracts/cli/`). Exit code 3
(`confirmation_required`) means the platform must decide; Harness owns workspace preparation,
agent scheduling and delivery state. Golden vectors for the 0.1.0 approval digests stay in
`tests/vectors/digests.json` for importing internal-trial tasks converted with `convert`.

## Imports from 0.1.0

0.1.0 (`.nexum/`) was internal only (D4). `nexum convert` turns those tasks into
`.harness/tasks/` once: spec/plan/review become artifacts, approvals become
`approval.recorded` (with the 0.1.0 spec digest in the note), the latest evidence becomes
`verification.completed`, and `input.yaml` keeps `converted_from`.
