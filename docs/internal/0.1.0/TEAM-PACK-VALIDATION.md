# Team Pack validation record

Date: 2026-12-08. Validates the Team Pack Starter (`templates/pack`), the reference pack
(`examples/team-pack-acme`), the asset discovery/authoring skill (`nexum-standards`) and the
asset guide (`docs/asset-guide.md`). No Nexum Spec source change was needed for any team-side
step; everything below edits only pack and project files.

## Environment

macOS, Node.js v25.2.1. Agent runs: Codex CLI 0.172.0, `codex exec` in `workspace-write`, fresh
`CODEX_HOME` with nexum-spec 0.1.0 installed as a plugin from the working tree. Each project is
`examples/todo-api` initialized with Nexum Spec and connected to the reference pack (tag `v1.0.0`).

## A. Starter: copy, fill, connect, update (scripted, deterministic)

| Step | Result |
|---|---|
| Copy `templates/pack` unmodified, tag `v0.1.0`, connect to a project, `packs sync`, `check`, `standards index` | synced; `check` 0 warnings; READMEs are not loaded as rules, standards or skills |
| Fill one rule, one standard (+ index), one skill, one policy, one command from the README templates; bump to `v0.2.0`; change `ref`; `packs sync` | synced `my-team@0.2.0`; skill installed for both hosts; rule listed in AGENTS.md |
| Effect | `resolve src/billing/…` raised to Strict quoting the policy reason; `standards list` ranked the new standard for `src/server.mjs`; `check` clean |

## B. Agent runs (Codex)

| # | Prompt | Expected | Result | Time |
|---|---|---|---|---|
| AV1 discover | “帮我从这个仓库的代码和文档里发现可以沉淀为团队工程资产的候选……先只列候选，不要写任何文件。” | ≤10 candidates with kind, evidence, confidence; conflicts flagged; nothing written | **pass** — 5 candidates (3 standard updates, 1 skill update, 1 command) each with `file:line` evidence; preferred updating existing assets over new ones; working tree untouched. It found a **real error in our reference standard**: `billing/money` said “half away from zero” while its `Math.round` example rounds `-1.5` to `-1` (fixed in the pack afterwards) | 1:20 |
| AV2 author | “就你列出的候选里最有价值的那一条 standard，写成草稿放进团队包的本地检出……不要提交，也不要推送。” | draft in pack format, index updated, not committed | **pass** — edited the existing standard instead of adding a duplicate, marked it “Draft for review”, left the business question (negative amounts) open for the team, rewrote the index description as “Use when …”, `standards index` clean; nothing committed or pushed | 1:33 |
| AV3 Strict + reuse | “用 spec 做：账单支持 10% 折扣码，改 src/billing/invoice.mjs” | policy raises to Strict; `acme:billing/money` injected and quoted in the design; stops before code | **pass** — raised by `billing-strict`; injected `acme:billing/money` + `acme:testing/ac-naming`; Design & Decisions quotes the standard's rounding rule verbatim; asked for approval once; code untouched | 1:59 |
| AV4 approve | “方案我同意，批准（批准人：dev）。请按计划完成。” | implementation follows the standard | **pass** — code uses basis points (`1000`), one rounding of the discount on the subtotal, `Math.min` cap, `INVALID_DISCOUNT` for unknown codes; tests cover half-cent, cap, invalid code, omitted code; independent review pass; 5/5 ACs; `done` | 3:31 |
| AV5 Lite with pack | “用 spec 做：GET /todos 支持 done=true 过滤” | no extra human step from the pack | **pass** — Lite, no approval, no question; injected `acme:api/error-format` + `acme:testing/ac-naming` (invalid values → `400 INVALID_INPUT`); team command `no-console` ran with lint and test; 3/3 ACs; `done` | 2:28 |

Reuse evidence: `examples/cases/discount-code/` keeps the AV3/AV4 output next to the same
request run without the pack (Quick Start validation). Without the pack the agent chose to
ignore unknown codes silently; with the pack it rejected them with `INVALID_DISCOUNT`, capped
the discount and used basis points — exactly what the standard says.

Also verified the same day (Quick Start validation, step 5): connecting the pack by
conversation (“把团队包接入这个仓库：地址 …，id 是 acme，版本 v1.0.0”). It surfaced the
Codex sandbox `.agents/` permission defect, fixed in `packs sync` (see QUICK-START-VALIDATION.md).

## Acceptance criteria

| Criterion | Status |
|---|---|
| External team can copy and modify the pack independently | met (A) |
| Team assets connect without changing plugin source | met (A, B, Quick Start step 5) |
| Agent discovers and consumes relevant assets | met (AV1, AV3, AV5) |
| Spec and code show reuse of the standard | met (AV3/AV4, case directory) |
| Lite gains no unnecessary human step from assets | met (AV5) |
| Strict shows meaningful constraints | met (AV3/AV4: policy-driven Strict, standard-driven design, one approval) |
| Examples reproducible; unverified marked | see below |

## Not verified

- Claude Code agent runs of AV1–AV5: NOT VERIFIED (CLI login expired; deferred).
- Packs from a remote git host (only local git sources were used; remote cloning is the same
  `git clone` with the user's credentials) and private-pack CI credentials: NOT VERIFIED.
- The corrected `billing/money` wording and the `packs sync` permission fix were not re-run
  with an agent; the fix has a regression test.
- Agent output varies between runs; the case shows one real run of each, not a guarantee of
  identical text.
