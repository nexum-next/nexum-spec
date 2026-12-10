# Configuration reference

Everything lives in git. Humans edit YAML; only the tool writes JSON.

```
<your repo>/
├── AGENTS.md / CLAUDE.md          # managed block (between nexum-spec:begin/end) + your own content;
│                                  # a CLAUDE.md that only imports @AGENTS.md gets no second copy
└── .nexum/
    ├── project.yaml               # commands, default profile, packs, policy, profile tuning
    ├── packs.lock.json            # resolved pack commits (commit this)
    ├── packs/<id>/                # pack checkouts (gitignored)
    ├── rules/*.md                 # project must-follow rules (optional)
    ├── standards/index.yml + **/*.md   # project standards (optional)
    └── tasks/<id>/                # contract.json, spec.md, plan.md, review.md, evidence.json
```

## Knobs and profiles

A profile is a bundle of six knobs (`profiles/knobs.yaml`). Values are ordered from least to
most rigorous.

| Knob | Values | Lite | Strict |
|---|---|---|---|
| `clarify` | blocking → standard → deep | blocking | deep |
| `spec_depth` | brief → full | brief | full |
| `plan` | inline → file | inline | file |
| `approval` | none → before_code | none | before_code |
| `tests` | affected → ac_traced → tdd | affected | tdd |
| `review` | self → independent | self | independent |

Resolution for a task: `max(profile defaults + task overrides, policy floor)` per knob.

- **Profile defaults** can be tuned by packs (in order) and then the project, in any direction:
  they define what "lite" and "strict" mean for this team.
- **Policy floors** come from every pack and the project and only ever raise. A project
  cannot remove a pack's policy; a task cannot override below the floor (it is clamped and
  reported).
- If a policy sets `minimum_profile`, a task requesting a lower profile is raised to it.

## `.nexum/project.yaml`

```yaml
schema: nexum.project/v1
name: my-service
default_profile: lite

packs:                                  # applied in order
  - id: acme-backend                    # equals the pack's nexum-pack.yaml id
    source: git@github.com:acme/nexum-pack-backend.git   # git URL or local path
    ref: v1.2.0                         # tag/branch; the commit is locked in packs.lock.json

commands:                               # what `nexum verify` runs; reference as cmd:<id>
  - id: lint
    run: pnpm lint
    required: true                      # required commands always run; others run when referenced
  - id: test
    run: pnpm test
    required: true
  - id: e2e
    run: pnpm e2e
    required: false
    timeout_s: 900

policy:
  - id: payments
    when: { paths: ["src/payments/**"] }   # omit `when` to apply to every task
    minimum_profile: strict
    require: { tests: tdd }                # optional per-knob floors
    reason: Money movement must be approved before code changes.

profiles:                               # optional tuning of defaults
  strict: { tests: ac_traced }
```

Commands run with the repository root as working directory and must not modify tracked or
untracked source files (verification fails if the candidate changes during the run).

Command ids are unique across packs and the project. When the project defines a command with
the same id as a pack command (for example `test`), the project's `run` replaces the pack's
for this repository; if the pack marks it required, it stays required. Two packs defining the
same id is an error until the project defines that id itself.

## Team packs

A pack is any git repository with this layout (template: `templates/pack/`):

```
nexum-pack.yaml        # schema nexum.pack/v1: id, version, profiles, policy, commands
rules/*.md             # must-follow rules, listed in every project's managed block
standards/index.yml    # one-line descriptions for on-demand standards
standards/<folder>/<name>.md
skills/<name>/SKILL.md # installed as nexum-pack--<pack>--<name> for Claude Code and Codex
```

Versioning: tag releases; projects pin `ref` and `packs.lock.json` records the exact commit.
`nexum packs sync` reproduces the locked state; `nexum packs sync --update` moves to the
latest commit of `ref`. Running tasks record the pack commits and standard digests they used.

## Standards index

```yaml
api:
  error-format:
    description: JSON error response shape and HTTP status codes   # one sentence, for matching
    applies_to: ["src/api/**"]                                      # optional ranking hint
```

Standard ids: `<pack-id>:<folder>/<name>` or `project:<folder>/<name>`.

## Spec conventions the tool relies on

- Sections are found by the English key in parentheses: `## 验收标准 (Acceptance Criteria)`
  or simply `## Acceptance Criteria`.
- Acceptance criteria: list items starting with `AC-<n>`.
- Verification mapping: `- AC-01: cmd:<id>, test:<name>, manual: <steps>, review`.
  `review` needs a `Verdict: pass` in review.md when `review=independent`; under `review=self`
  the agent's own review covers it (reported as a warning), unless a review.md says otherwise.
- Approval binds Goal, Scope, Non-goals, Acceptance Criteria, Design & Decisions and
  Risks & Rollback in spec.md. Changing any of them invalidates the approval. plan.md is
  recorded at approval time; later plan edits are reported by verify but need no re-approval.
