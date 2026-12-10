# Golden vectors

Inputs and expected outputs generated from the original JavaScript implementation of the
0.1.0 tool. They pin behaviour that must not drift:

| File | What | Checked by |
|---|---|---|
| `digests.json` | 0.1.0 `spec_digest` (contract sections of `spec.md`) and `plan_digest` | `tests/vectors.test.mjs` through `nexum digest` (also what `convert` relies on, and what Nexum Coding Harness re-computes for imported 0.1.0 approvals) |
| `glob.json` | glob semantics of `policy.yaml` `when.paths` | `cargo test` (`util::glob_vectors`) |
| `yaml.json` | the YAML subset Core reads (`config.yaml`, `input.yaml`, `policy.yaml`, SKILL frontmatter) | `cargo test` (`yaml::vector_tests`) |

Artifact digests of the v1 protocol are plain `sha256:` + hex of the file bytes
(`tests/vectors.test.mjs`). Changing an expected value is a breaking change.

## Digest definitions (0.1.0)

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
