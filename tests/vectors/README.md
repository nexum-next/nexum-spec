# Golden vectors

Inputs and expected outputs of the internal tool's deterministic functions, generated from the
original JavaScript implementation (`scripts/nexum.mjs`, nexum-spec 0.1.0). They are part of the
compatibility contract: an implementation of the tool, or of the Nexum task protocol (Nexum
Coding Harness, `packages/workflow-schema/src/nexumSpec/`), must reproduce them exactly.
Changing an expected value is a breaking change.

| File | What | Consumers |
|---|---|---|
| `digests.json` | `spec_digest` of `spec.md` and `plan_digest` of `plan.md`, as stored in `approval.records[]` and `evidence.runs[].spec_digest` | this repo, Harness |
| `policy.json` | profile + policy-floor resolution (`resolve --json`, without the `profiles` listing) | this repo, Harness |
| `glob.json` | glob semantics of `policy[].when.paths` and standards `applies_to` | this repo, Harness |
| `yaml.json` | the YAML subset accepted in `.nexum/project.yaml`, packs and indexes | this repo |
| `tree.json` | digest of a local (non-git) pack checkout, stored as `local:<digest>` in `packs.lock.json` | this repo |

Strings are the exact file contents (UTF-8). Digests are `sha256:` + lowercase hex.

## Digest definitions (summary)

- `spec_digest`: split `spec.md` (CR/CRLF → LF) into `## ` sections outside code fences; a
  section's key is the text in the trailing parentheses of its heading, else the heading,
  trimmed and lower-cased; a repeated key keeps the last section. For each of `goal`, `scope`,
  `non-goals`, `acceptance criteria`, `design & decisions`, `risks & rollback` (in that order)
  take `## <key>\n<normalized body>` (missing section → empty body) and join them with `\n\n`.
  Normalizing removes `<!-- … -->` comments, trims trailing whitespace of each line, drops
  blank lines. Whitespace means the ECMAScript `\s` set.
- `plan_digest`: replace `[x]`/`[X]` by `[ ]` in checkbox items (line start, optional
  whitespace, `-` or `*`, optional whitespace, then the box), then normalize as above (no CR
  normalization) and hash.

## Running

```bash
node --test tests/vectors.test.mjs                                    # default implementation
NEXUM_SPEC_BIN=cli/target/release/nexum node --test tests/vectors.test.mjs
node tests/vectors/generate.mjs --check                               # recompute and diff
```

`tests/vectors/cli.mjs` observes every function through the CLI only (for example a YAML
document is embedded, indented, as a policy `reason` and read back from `resolve --json`), so
the same code checks any implementation.
