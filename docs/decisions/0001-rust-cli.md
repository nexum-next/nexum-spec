# 0001 — Rewrite the internal tool in Rust

Status: accepted · Date: 2026-12-10 · Applies from: the first release (0.1.0)

## Context

The plugin's Skills call one deterministic internal tool for everything that must not rest on an
agent's say-so: task routing, policy floors, team-pack locking, approval digests, verification
runs and the `check` command used in CI. Until now that tool was `scripts/nexum.mjs`
(~1,800 lines, Node.js built-ins only), so every user needed Node.js ≥ 18 on `PATH`, in every
repository, whatever language the repository uses. The plugin has not been released yet, so this
is the cheapest moment to remove that requirement.

The maintainers do not review generated code line by line. Correctness of any implementation
therefore has to be shown by black-box tests and shared golden vectors, not by code reading.

## Decision

Replace the Node.js tool with a single static Rust binary (`cli/`, crate `nexum-spec`, binary
`nexum`). The plugin calls it through a small launcher, `bin/nexum` (POSIX sh) or
`bin/nexum.cmd` (Windows `cmd`/PowerShell).

Rust because it produces one self-contained executable per platform with no runtime to install,
starts instantly, and has mature, widely used crates for the few things the standard library
lacks (`regex`, `sha2`, `chrono`, `unicode-normalization`).

## What stays the same

Everything a user, an agent or Nexum Coding Harness can observe:

- Subcommands, flags, positional arguments, `--json` output, human output text, and exit codes:
  `0` ok, `1` verification failed / `check` found errors / unexpected failure, `2` usage or
  configuration error, `3` refused by a process rule.
- File formats and their byte layout: `contract.json`, `evidence.json`, `packs.lock.json`
  (two-space JSON, same key order), `.nexum/project.yaml`, the managed block, `.gitignore` lines.
- Digests: `spec_digest`, `plan_digest`, standard digests, the candidate `worktree_digest` and
  the `local:` tree digest of non-git packs are byte-identical to the JS implementation.
- The YAML subset accepted in config files, glob semantics, profile and policy resolution,
  and the plugin layout (`skills/`, `profiles/`, `templates/`, `schemas/` are read at run time
  from the plugin root, exactly as before).

How this is proven:

- The existing Node test suite became implementation-agnostic: `NEXUM_SPEC_BIN` points
  `tests/helpers.mjs` at any implementation, and the YAML/glob unit tests became CLI-level cases.
  The suite passed against both implementations before the JS one was removed.
- `tests/vectors/*.json` hold golden vectors generated from the JS implementation: spec and plan
  digests (the approval binding), policy resolution, glob matching, YAML parsing and the local
  pack tree digest. `tests/vectors.test.mjs` replays them through the CLI. Nexum Coding Harness
  (`packages/workflow-schema/src/nexumSpec/`) can check its TypeScript digest code against the
  same `tests/vectors/digests.json`.

Node.js remains a **development** tool only (the test suite and `scripts/dev/check-manifests.mjs`
run on it). Nothing the plugin runs for users needs it.

Known, accepted differences (behaviour that was never deterministic or never reachable in
practice):

- An unexpected internal failure (for example a corrupt `contract.json`) prints a one-line
  `nexum: …` message instead of a Node.js stack trace. The exit code stays `1`. Parser error
  texts for malformed JSON or malformed double-quoted YAML strings differ in wording.
- Sorting that used `String.prototype.localeCompare` (standards with equal scores, the file
  order of the `local:` digest) follows the ICU root order exactly for ASCII names. For
  non-ASCII names the JS result depended on the machine's locale; Rust orders them after ASCII
  by code point.

## Distribution

- `.github/workflows/release.yml` (manual dispatch with the version) builds `nexum` for
  `aarch64-apple-darwin`, `x86_64-apple-darwin`, `x86_64-unknown-linux-musl`,
  `aarch64-unknown-linux-musl` (static) and `x86_64-pc-windows-msvc`, runs the test suite
  against each native binary that the runner can execute, then creates a release commit on top
  of the chosen `main` commit that adds `bin/nexum-<target>[.exe]` and `bin/SHA256SUMS`, tags it
  `vX.Y.Z`, and attaches the same files to a GitHub release. `main` itself never carries
  binaries; users install the plugin from the tag, as before, and get the binaries with it.
- The launcher picks `bin/nexum-<target>` from `uname -s`/`uname -m` (Windows: the `.exe`).
  In a source checkout without release binaries it falls back to `cli/target/release/nexum`
  (then `cli/target/debug/nexum`). If nothing matches it exits `2` with a message naming the
  platform it detected, the file it looked for, and how to build one
  (`cargo build --release --manifest-path cli/Cargo.toml`).
- The Skills call `<plugin>/bin/nexum` instead of `node <plugin>/scripts/nexum.mjs`.

## Consequences

- Users need only `git` (and a POSIX shell for the verification commands they configure).
- Contributors need a Rust toolchain to change the tool, and Node.js to run the tests.
- Each release tag carries about 5 binaries (a few MB). The release workflow, not a developer
  machine, is the only place they are produced.
