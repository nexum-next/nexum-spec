# Changelog

## 0.3.3 — 2026-12-13

- Define scoped engineering defaults once in `~/.config/nexum-spec/config.yaml` or under `$XDG_CONFIG_HOME`. Matching Git origins inherit the source without a project configuration file. Each task still records the resolved commit.
- Keep project checks and waivers when inheriting a source or changing it through `setup`. Managed and project sources take precedence over user defaults. Explicit external configurations remain isolated.
- Reject ambiguous profile matches and require a literal Git host and organization. See [configuration](docs/configuration.md) for rollout and verification.

## 0.3.2 — 2026-12-13

Hub-agnostic external configuration and isolated state directory support for CI, worktree runners, and external orchestrators:

- **External Config & State Directory (`--config <file>` / `NEXUM_SPEC_CONFIG`, `--state-dir <dir>` / `NEXUM_SPEC_STATE_DIR`)**: Run `nexum context`, `nexum eval`, `nexum summary`, `nexum policy explain`, and protocol commands with an external config file and external task/anchor state directory without creating or mutating `.harness/` inside the business repository.
- **Gitignored Local Overlay (`.harness/local/managed-config.yaml`)**: Automatically merges an optional gitignored local projection monotonically over `.harness/config.yaml` (unioning `checks:`, applying pinned `engineering:` and explicit `waivers:`) with zero Git dirty state.
- **Structured `changed_files` in `nexum eval --json`**: Includes the observed repository `changed_files` array in the JSON output envelope for deterministic downstream auditing.

## 0.3.1 — 2026-12-13

Zero-spelling onboarding and explicit Lite / Full mode triggers across Claude Code and Codex:

- **Explicit `lite` and `full` Skills (`skills/lite/`, `skills/full/`)**: Invoke `/lite` (`/nexum-spec:lite`) or `$lite` to explicitly stay in native agent workflow (Lite SDD, suppressing Superpowers), and `/full` (`/nexum-spec:full`) or `$full` to explicitly run Superpowers (Full SDD) — no need to spell `nexum`. `skills/spec/` remains the auto-routed entry with Chinese/English natural-language triggers.
- **Explicit Mode & Plugin Preflight (`nexum context --mode auto|lite|full`)**: Propagates explicit user selection (`requested_sdd` + `selected_by: user`) through the local session anchor into `nexum eval` (`input.yaml` audit trail), prints strong user-override guidance to prevent Superpowers auto-escalation on Lite tasks, and checks host Superpowers installation status up front so agents never waste tokens fabricating `docs/superpowers/`.
- **One-Command Zero-Spelling Onboarding (`nexum init`)**: Idempotently merges Claude Code lifecycle hooks into `.claude/settings.json` (`--claude`) and appends a concise `<!-- nexum-spec:start -->` guidance block to `AGENTS.md` (`--codex`), with `--all` (default), `--dry-run`, `--force`, and `--json`.

## 0.3.0 — 2026-12-13

Pure **Context + Eval** architecture for both **Lite SDD** (`Nexum Context + Native Agent + Nexum Eval & Artifacts`) and **Full SDD** (`Nexum Context + Superpowers + Nexum Eval & Artifacts`), while keeping 100% compatibility with Task Protocol v1 (`.harness/tasks/<id>/`).

- **Native Passthrough Lite SDD (`sdd: native`)**: Removed the bundled `starter-pack/sdd/lite/` workflow and workflow-coupled `AC-01` baseline requirement so Lite SDD never forces half-page specs, TDD, single-turn limits, or plan/subagent restrictions. Standard tasks record `sdd: { source: third_party, name: native, entry: host:native }`. Team-defined custom SDDs under `sdd/<name>/SKILL.md` remain fully supported.
- **Zero-Noise Context Routing (`nexum context`)**: Fixed domain rule and skill leakage when no `policy.yaml` rule matches — standard tasks now receive only `baseline` (plus any frontmatter `always: true` rules/skills), never unrelated domain rules or skills.
- **Worktree-Aware Local Session Anchor (`cli/src/anchor.rs`)**: `nexum context` records a lightweight local anchor outside Git (`<git-common-dir>/nexum-spec/active-context.json`, falling back to cache dir in read-only `.git` sandboxes) so `nexum eval` preserves the true pre-work `base_commit`, requirement `--query` title, pinned engineering asset commit (D5), and keyword-matched policies — even across mid-task `git commit`s and Superpowers git worktrees.
- **Truthful Eval & Coverage Reporting (`nexum eval`)**:
  - Objective SDD recording (`--sdd <native|superpowers|<custom>>`, auto-detecting `superpowers` only when both `docs/superpowers/` artifacts changed and the host plugin is installed).
  - Incremental `.harness/specs/*.md` capture via `git diff` relative to the task's `base_commit` (historical specs from earlier tasks never leak), plus `--artifact <path>...` for arbitrary native docs.
  - Built-in default `tree_ignore` (`.harness/specs/**`, `docs/superpowers/**`) merged with policy `require.tree_ignore`.
  - Honest coverage reporting: distinguishes `✅ PROBES ONLY (no repo tests recorded)` from `✅ VERIFIED`, and adds `--check <id>=<cmd>` so native agents can pass ad-hoc project test/lint commands to Core for tamper-evident code-tree binding without requiring `.harness/config.yaml` setup.
  - Pre-code `--checkpoint` mode (`nexum eval --checkpoint --approved-by <name>`) records design approvals strictly before business code edits, eliminating `policy.approval_late` in Superpowers workflows.
- **4-Mode Benchmark (`examples/cases/four-mode-native-vs-superpowers/`)**: Verified across 16 real Codex CLI runs (2 scenarios × 4 modes × 2 reps) — Lite SDD adds only +1.9% tokens over native Codex with 100% tamper detection; Full SDD achieves 100% `policy: met` with -19.9% latency vs native Superpowers.

## 0.2.0 — 2026-12-12

The Starter Kit: a new task model built on decisions D1–D8 of the technical design
(`docs/design/starter-kit-technical-design.html`). Not compatible with 0.1.0 task files; use
`convert` once.

- Core is one Rust binary with a versioned JSON protocol (`docs/protocol.md`, JSON Schemas in
  `contracts/`): `setup`, `discover`, `prepare`, `register`, `record`, `verify`, `resume`,
  `finalize`, `check`, `convert`, `digest`, `version`. The plugin and Nexum Coding Harness call
  it the same way. No Node.js at run time.
- Task data lives in `.harness/tasks/<id>/` with `kind`/`version` markers: `input.yaml` (written
  once), append-only `runs/*.jsonl` events as the only source of truth, and `output.yaml`
  generated by `finalize` and rebuildable from the events. Legacy Harness tasks
  (`manifest.json`) are detected and never written.
- SDDs replace the Lite/Strict profiles. Two methods: the official Lite SDD ships in the
  Engineering Starter Pack (`starter-pack/`) for local, easy-to-revert changes; risky changes use
  **Superpowers**, installed from the host's plugin marketplace and never bundled or rewritten.
  The Starter Pack Policy routes payment paths to `superpowers`, and Lite stops and suggests it.
  The `spec` Skill maps Superpowers' steps to Core calls (design doc as the spec and the decision
  before code, red and green runs, the final review as `independent-review`). Whatever the SDD,
  the spec lists each applicable team rule with the AC that proves it or why it does not apply,
  and reviews check the rule text. Teams add their own SDDs; third-party methods are recorded
  through their host entry with a verifiable version or `unknown`.
- Team engineering assets (`rules/ skills/ sdd/ policy.md policy.yaml`) come from a trusted
  source in `.harness/config.yaml`; each task resolves and records the commit it uses. Resume
  stops for a user decision when the source address or the resolved commit changed.
- Multi-repository tasks: the user confirms the home repository, each repository delivers on
  its own, the home repository collects per-repository delivery status, and late merges are
  backfilled.
- The plugin guides and records: Policy produces hints, approvals are recorded events with
  artifact digests, `check` reports and exits 0. Enforcement belongs to Harness.
- Resume keeps every Run (`retry_of`), including failed ones, across hosts and machines.
- `policy.yaml` format: draft for review (`docs/policy.md`). An optional check registry
  (`checks:` with `id`, `command`, `repositories`, `covers`): `verify` with only an id runs the
  registered command (`command_source: registry`), and `check` reports
  `check.command_mismatch` when another command ran for a registered id.
- Policy matches are recorded: `policy.matched` events from the planned paths at `prepare` and,
  the first time a rule matches the files actually changed, from `register`, `record`, `verify`
  and `resume` (returned as hints and warnings). `prepare` warns when the Policy has path rules
  and no planned paths were given. Hints note an SDD the rule does not accept, and `check`
  reports `policy.sdd_mismatch`. `output.yaml` `policy` lists each matched rule with the state of
  its obligations (`met` or `open`). `discover` takes `planned_paths` too and returns the matching
  rules and the SDD they ask for (`sdd_suggestion`; for `superpowers`, the host entry and how to
  install it), so the agent picks the method before `prepare` instead of switching on `resume`.
- **Context & Eval architecture (SDD-first, zero dual-controller)**: `nexum context` (stateless
  L0 hard-invariant injection with CJK-aware token budget, keyword+path routing, and risk-tiered
  `Method (suggested)` routing between builtin `lite` and policy-required SDDs), `nexum eval`
  (diff-scoped portable `probes:` defaulting to `scope: changed_lines` for `regex_forbid` with zero
  legacy-debt false positives, central/repo-mapped checks, auto-registration of `.harness/specs/*.md`,
  informational `--approved-by`, scoped code tree via `tree_ignore`, and `--strict` CI mode),
  `nexum summary --markdown` (PR Delivery Evidence Card), native zero-Node `nexum hook`
  (`session-start | pre-tool-use | stop` with per-session rule deduplication), `nexum assets lint`,
  and `nexum policy explain`. `.harness/config.yaml` adds optional `checks:` (always executed on
  standard Lite tasks alongside explicit `covers: [baseline]` probes) and time-bounded `waivers:`.
  `check` fails closed on missing code tree snapshots (`verification.unverified_tree`) and enforces
  `require.review: independent` (`policy.review_missing`). Ships ready-to-use templates for GitHub
  Actions PR evidence cards (`templates/github-actions/nexum-eval.yml`) and zero-Node Claude Code
  lifecycle Hooks (`templates/hooks/claude-code-hooks.json`), plus Round 4 Context+Eval benchmark
  data (`examples/cases/invoice-lifecycle-context-eval/`).
- Agent verbs: `nexum task start | decide | verify | done | resume` with short options and a few
  lines of text, on top of the same commands and events. Core finds the task, registers changed
  artifacts (including Superpowers' design docs and plans), auto-selects host-installed Superpowers
  with its version, lists team skills alongside rules, runs the registered checks the Policy
  requires (keeping failure tails on `--expect fail`), reruns them at `done` when the code changed,
  and records the delivery state. Engineering asset cache falls back automatically when the user
  cache directory is read-only in a sandbox, and `content_tree` uses a temporary
  `GIT_OBJECT_DIRECTORY` with `.git/objects` as an alternate so tamper detection stays intact even
  when `.git` is read-only. The `spec` Skill uses only these verbs and eliminates protocol/schema
  reads (round 3 case `examples/cases/invoice-lifecycle-verbs/`: Core calls 16–25 → 5, protocol
  reads 14–34 → 0, tamper detection 3/3).
- Two entry Skills: `spec` runs tasks and handles setup and conversion. `grill-with-rule`
  turns evidence and confirmed engineering decisions into team asset drafts.
- Release downloads include one installable plugin ZIP and its SHA-256 checksum.
- Evidence state: candidates, `repo.observed` and approvals record each repository's content
  tree (Git tree id; unchanged by committing the same content), and CI results bind to the tree
  of the commit CI built. `output.yaml` marks each check `current` (a passing check of code that
  changed since makes the status `partial`), adds `verification.assurance` (the weakest source:
  `ci` > `program` > `manual` > `agent`, or `none`), and gives each approval its artifacts and a
  `state` (`current`, `artifacts_changed`, `superseded`). `approval.recorded` adds `candidates`
  (tree and changed files at the decision). `check` reports `approval.stale`,
  `verification.stale` (also when the working tree now differs from the code a check ran on,
  e.g. an edit after `finalize`) and `policy.approval_late`; Policy obligations accept only
  current evidence. Task data from pre-release builds stays readable: its `output.yaml` is reported as
  `output.older_format` until `finalize` with `rebuild: true`.

## 0.1.0 — internal trial

Kept for reference; see `docs/internal/0.1.0/`.

- The internal tool is a single Rust binary (`cli/`, called through `bin/nexum`), so the plugin
  needs no Node.js or other runtime. Release tags carry prebuilt binaries for macOS and Linux
  (arm64, x64) and Windows x64. Behaviour, output and file formats are unchanged; golden vectors
  in `tests/vectors/` pin the digests for Nexum Coding Harness
  ([decision record](docs/decisions/0001-rust-cli.md)).

- Reuse the task scan and injected standards across phases. Lite handles blocking clarification
  while writing the Spec, and the final Verify runs the full checks once on the delivery candidate.
- The internal candidate command prints the exact fingerprint for reviewers before Verify,
  without reading plugin internals or running checks.

Fixed during the release-readiness review:

- A `review` verification mapping no longer fails Lite tasks (`review=self`); the agent's
  self-review covers it and verify reports a warning.
- A project command with the same id as a pack command now overrides it (a pack-required
  command stays required) instead of making every command fail with "duplicate command id".
- `setup` no longer writes the managed block into a CLAUDE.md that imports `@AGENTS.md`, and
  removes such a duplicate if one exists.

- `--paths a b` (space-separated, as agents often write it) now keeps every path; before, only
  the first one was kept. Found in a real Codex run.

- `packs sync` no longer aborts when a host skill directory is not writable (Codex's
  workspace-write sandbox protects `.agents/`): the pack is synced and locked, the other host
  gets the skills, and the output says which directory still needs them. Found in a real Codex run.

Changed during the review:

- Team Pack Starter: `templates/pack` gains a root README (checklist, versioning) and copyable
  templates for rules, standards and skills; README files are never loaded as assets.
- Reference pack: standard `billing/money` and skill `billing-change`; case
  `examples/cases/discount-code` shows the same request with and without the pack.
- `nexum-standards` covers discovering and authoring rules, standards, skills, policies and
  commands as candidates and drafts (never publishes). New `docs/asset-guide.md`.
- Quick start: `docs/quick-start.md`, `docs/team-pack-quick-start.md`, practice repository
  `examples/quick-start/make-sandbox.sh` and the real outputs in `examples/quick-start/expected/`.

- Approval binds the spec's contract sections only. Editing plan.md steps after approval no
  longer requires re-approval; verify reports it as a warning.
- With Superpowers, Strict tasks ask for approval once, after the plan (brainstorming's own
  spec review step is skipped).
- `setup` reminds you to commit the setup files before the first task.
- Added `docs/troubleshooting.md`; README states supported platforms and the tested Codex version.

- Skills: nexum-spec (routing and controller), nexum-setup, nexum-clarify, nexum-specify,
  nexum-plan, nexum-implement, nexum-review, nexum-verify, nexum-standards.
- Profiles `lite` and `strict` as bundles of six knobs; team/project tuning; policy floors that only raise.
- Team packs from git, locked by commit, with rules, indexed standards, skills, policy and commands.
- Internal tool (`bin/nexum`, a Rust binary built from `cli/`; no runtime needed): setup, packs, resolve, new, tasks,
  profile, approve, status, standards, verify, check.
- Task protocol `nexum.task/v1` and evidence `nexum.evidence/v1` with JSON Schemas and the
  Nexum Coding Harness mapping.
- Claude Code and Codex plugin manifests and marketplaces from one repository.
