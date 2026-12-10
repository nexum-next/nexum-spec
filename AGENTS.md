# Contributing to Nexum Spec (agent guide)

- Product surface = `skills/`. Keep each SKILL.md focused, imperative and host-neutral
  (Claude Code and Codex). Frontmatter `name` must equal the directory name.
- `cli/` (Rust, binary `nexum`, called via `bin/nexum`) is an internal tool, not a product CLI. Add a subcommand only for
  something that must not rest on an agent's say-so (policy resolution, digests, running
  verification, state checks). Few, well-known crates; no runtime for users (Node.js is a
  dev-only test runner). Behaviour is pinned by `tests/` and `tests/vectors/` (see
  docs/decisions/0001-rust-cli.md).
- The task protocol (`schemas/`, `docs/harness-mapping.md`) is a compatibility contract with
  Nexum Coding Harness. Changing a field requires a schema version bump and a mapping update.
- Before finishing: `cargo test --manifest-path cli/Cargo.toml`,
  `cargo build --release --manifest-path cli/Cargo.toml`, `npm test`,
  `node scripts/dev/check-manifests.mjs`, `bash examples/try-it.sh`.
  Skill wording changes also need the relevant scenarios in `evals/scenarios.md` re-run.
- Keep versions in package.json and all plugin/marketplace manifests identical.

## Releasing

1. Bump the version in `package.json`, `cli/Cargo.toml` (and `cli/Cargo.lock`), `.claude-plugin/plugin.json`,
   `.claude-plugin/marketplace.json`, `.agents/plugins/marketplace.json` and `.codex-plugin/plugin.json`;
   `node scripts/dev/check-manifests.mjs` must pass.
2. Move the CHANGELOG's "unreleased" entries under the new version with today's date.
3. Run `npm test` and `bash examples/try-it.sh`. If skill wording changed, re-run the affected
   scenarios in `evals/scenarios.md` against the installed plugin and record them in `evals/results/`.
4. Commit and push to main, then run the `release` workflow with the version (use `X.Y.Z-rc.N`
   for candidates). It builds and tests the binaries and creates the tag `vX.Y.Z` on a release
   commit that adds `bin/nexum-<target>` and `bin/SHA256SUMS`. Users install from the tag;
   never move a published tag.
