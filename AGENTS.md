# Contributing to Nexum Spec (agent guide)

- Product surface: `skills/` (entry skills, host-neutral for Codex and Claude Code),
  `starter-pack/` (the Engineering Starter Pack with rules, skills, policy, and optional custom
  SDDs), and Core (`cli/`, Rust, called through `bin/nexum`). Frontmatter `name` must equal the
  skill's directory name.
- Core is the only writer of task data. Every call is a subcommand with a versioned JSON
  request/response; the JSON Schemas in `contracts/` are the compatibility contract with Nexum
  Coding Harness. Changing a field's meaning needs a protocol version bump
  (`docs/compatibility.md`); additions must be optional.
- Decisions D1–D8 in `docs/design/starter-kit-technical-design.html` are binding: the plugin
  guides and records, it never enforces; Run events are the only source of truth; no project
  lock file; legacy Harness tasks are read-only.
- Few, well-known crates; no runtime for users (Node.js is a dev-only test runner).
- Before finishing: `cargo test --manifest-path cli/Cargo.toml`,
  `cargo build --release --manifest-path cli/Cargo.toml`, `npm test`,
  `node scripts/dev/check-manifests.mjs`, `bash examples/try-it.sh`. Skill or Lite wording
  changes also need a real-agent run of the account-callback case (`examples/cases/`).
- Keep versions in package.json, cli/Cargo.toml and all plugin/marketplace manifests identical.

## Releasing

1. Bump the version in `package.json`, `cli/Cargo.toml` (and `cli/Cargo.lock`),
   `.claude-plugin/plugin.json`, `.claude-plugin/marketplace.json`,
   `.agents/plugins/marketplace.json` and `.codex-plugin/plugin.json`;
   `node scripts/dev/check-manifests.mjs` must pass.
2. Move the CHANGELOG's "unreleased" entries under the new version with today's date.
3. Run the checks above.
4. Merge to main, then run the `release` workflow with the version (use `X.Y.Z-rc.N` for
   candidates). It builds and tests the binaries and creates the tag `vX.Y.Z` on a release
   commit that adds `bin/nexum-<target>` and `bin/SHA256SUMS`. The release also includes a plugin
   ZIP and its checksum. Never move a published tag.

## Ecosystem Role & Protocol Boundaries

- **License & audience**: Public MIT open-source repository (`nexum-next/nexum-spec`). Keep all
  docs, examples, skills, and tests completely self-contained and free of private internal notes.
- **Role split**: Nexum Spec **guides and records** (Spec Coding layer: 12 versioned JSON CLI
  subcommands in Rust `cli/` -> `bin/nexum`, `skills/`, `starter-pack/`, and Draft 2020-12 JSON
  Schemas under `contracts/`). Enterprise enforcement, independent approval gates, and multi-tenant
  governance live in Nexum Coding Harness.
- **Contract source of truth**: `contracts/{common,config,event,input,output,policy}.schema.json`
  and `contracts/cli/*.schema.json` define protocol `v1` (`$id: https://nexum.dev/schemas/nexum-spec/v1/*`).
  Any field semantic change requires a protocol version bump per `docs/compatibility.md`.
