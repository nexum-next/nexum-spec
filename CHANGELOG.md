# Changelog

## 0.1.0 — unreleased

First version.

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
