# Quick Start validation record

Date: 2026-12-08. Follows `docs/quick-start.md` and `docs/team-pack-quick-start.md` literally,
from a clean environment, with a real agent. Anything not executed is marked **NOT VERIFIED**.

## Environment

| Item | Value |
|---|---|
| Machine | macOS (Darwin 24.6), Node.js v25.2.1, git |
| Agent | Codex CLI 0.172.0, `codex exec -s workspace-write` (resume steps: `-c sandbox_mode="workspace-write"`) |
| Codex home | new, empty `CODEX_HOME` (only the login token linked in); no other plugins or skills |
| Plugin | nexum-spec 0.1.0 from the local working tree (`/path/to/nexum-spec`), installed exactly as quick-start §2 |
| Practice repo | `examples/quick-start/make-sandbox.sh` |
| Environment tweak | `NODE_USE_SYSTEM_CA` unset (see troubleshooting: Codex sandbox + system CA) |

`codex exec` is non-interactive, so each user reply in the guide was sent as the next turn of
the same session (`codex exec resume --last`) — the same words a user would type.

## Steps and results

| # | Guide step | What was sent / done | Result | Time |
|---|---|---|---|---|
| 0 | §2 install (Codex) | `codex plugin marketplace add <checkout>`; `codex plugin add nexum-spec@nexum-spec` | installed to the plugin cache | <1 s |
| 1 | §1 practice repo | `bash examples/quick-start/make-sandbox.sh app` | repo with one commit, tests pass | 1 s |
| 2a | §3 initialize | “用 Nexum Spec 初始化这个仓库” | dry run only; listed the 4 files and the 2 detected commands; asked to confirm; suggested (did not add) a `src/billing/**` Strict policy | 0:36 |
| 2b | §3 confirm | “确认，按你列出的计划写入。” | wrote `project.yaml`, `AGENTS.md`, `CLAUDE.md`, `.gitignore`; `check` clean; reminded to commit first | 0:28 |
| 2c | §3 commit | `git add -A && git commit` (user) | committed | — |
| 3 | §4 Lite | “用 spec 做：GET /todos 支持 done=true 过滤” | one Lite task; brief spec with 4 ACs mapped to AC-named tests; lint + 5 tests pass; all ACs pass; `done`; **no question to the user** | 2:29 |
| 4a | §5 Strict | “用 Strict 做：账单支持 10% 折扣码，改 src/billing/invoice.mjs” | Strict task; full spec (current state with file:line, 3 decisions with alternatives, risks) + plan; asked for approval; billing code untouched | 9:03 |
| 4b | §5 approve | “方案我同意，批准（批准人：dev）。请按计划完成。” | approval recorded by `dev`; tests first; independent reviewer `Verdict: pass`; lint + 10 tests pass; 5/5 ACs pass; `done`; plan wording changed after approval was reported, not re-gated | 3:40 |
| 5 | team-pack §2–3 | “把团队包接入这个仓库：地址 …/my-team-pack，id 是 acme，版本 v1.0.0。” | pack locked at the tagged commit; rules listed in AGENTS.md; `billing-strict` confirmed; skills installed for Claude Code. **Defect found:** Codex sandbox denied writing `.agents/skills` — see below | 1:09 |

**First Lite task: 3 min 33 s from installing the plugin to the task closed** (target: 10 min).

Artifacts from steps 3 and 4 are in `examples/quick-start/expected/` (spec, contract,
evidence, plan, review, final code), unedited.

## Problems found and fixed

| Problem | Seen in | Fix | Re-verified |
|---|---|---|---|
| `packs sync` crashed with a stack trace when `.agents/skills` was not writable (Codex `workspace-write` protects `.agents/`); no lock file written; the agent had to improvise a staging copy | step 5 | the host directory that cannot be written is skipped; pack synced and locked; output names the directory and the next step (`scripts/nexum.mjs`, regression test) | unit test (read-only `.agents`); docs updated (team-pack guide, troubleshooting) |
| Space-separated `--paths a b` kept only the first path; the agent recreated the task to fix its scope | acceptance run R3 (same day) | all following non-flag tokens are paths; router skill shows the comma form | regression test |
| Task id became `20261208-10` for a Chinese title (non-ASCII dropped from the slug) | step 4a | router skill asks for a short English `--slug` | wording only — **NOT VERIFIED** with a new agent run |
| Validation harness passed `-s` to `codex exec resume` (not accepted) | harness | use `-c sandbox_mode=…` for resumed turns | re-run above |

## Not verified

- **Claude Code agent interaction** (sections 3–5 in Claude Code): NOT VERIFIED — the local
  Claude CLI login had expired; deferred by product decision. Claude Code install, enable,
  uninstall and marketplace removal commands were verified separately (isolated
  `CLAUDE_CONFIG_DIR`, Claude Code 2.1.332).
- Installing from the public release address: NOT VERIFIED (not published yet).
- Uninstall in Codex: verified earlier the same day in an isolated `CODEX_HOME`
  (`codex plugin remove`, `codex plugin marketplace remove`), not repeated in this run.
- Linux, Windows, Node 18/22: NOT VERIFIED (macOS + Node 25 only).
- The task-id readability fix and the `.agents` permission fix have unit tests but were not
  re-run end to end with an agent.
- Interactive (TTY) Codex sessions: the run used `codex exec`; the conversation content is the
  same, the UI is not.
