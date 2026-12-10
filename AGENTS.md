# Contributing to Nexum Spec (agent guide)

- Product surface = `skills/`. Keep each SKILL.md focused, imperative and host-neutral
  (Claude Code and Codex). Frontmatter `name` must equal the directory name.
- `scripts/nexum.mjs` is an internal tool, not a product CLI. Add a subcommand only for
  something that must not rest on an agent's say-so (policy resolution, digests, running
  verification, state checks). Zero runtime dependencies; Node >= 18.
- The task protocol (`schemas/`, `docs/harness-mapping.md`) is a compatibility contract with
  Nexum Coding Harness. Changing a field requires a schema version bump and a mapping update.
- Before finishing: `npm test`, `node scripts/dev/check-manifests.mjs`, `bash examples/try-it.sh`.
  Skill wording changes also need the relevant scenarios in `evals/scenarios.md` re-run.
- Keep versions in package.json and all plugin/marketplace manifests identical.

## Releasing

1. Bump the version in `package.json`, `.claude-plugin/plugin.json`,
   `.claude-plugin/marketplace.json` and `.codex-plugin/plugin.json`;
   `node scripts/dev/check-manifests.mjs` must pass.
2. Move the CHANGELOG's "unreleased" entries under the new version with today's date.
3. Run `npm test` and `bash examples/try-it.sh`. If skill wording changed, re-run the affected
   scenarios in `evals/scenarios.md` against the installed plugin and record them in `evals/results/`.
4. Commit, tag `vX.Y.Z` (use `vX.Y.Z-rc.N` for candidates), push the tag. Users install from the
   tag; never move a published tag.
