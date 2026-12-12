---
name: grill-with-rule
description: Turn existing engineering conventions into high-signal Nexum Context+Eval assets (probes, L0/L1 rules, skills, SDDs, policy.yaml) and validate them with assets lint and policy explain.
---

# Grill with rule

Turn a team's engineering decisions into **high-signal Context + Eval assets** an agent consumes with zero noise in later tasks.

1. **Read the evidence.** Start with the requested area, existing team assets, and relevant docs, ADRs, tests, code, and past incidents. Reuse an existing asset when it covers the same decision. Cite file/line or doc references for every proposal.
2. **Resolve decisions.** Look up facts yourself. Ask only questions whose answers change the asset: intended behavior, exact scope (`paths` / `keywords`), exceptions, or enforceable check. Show conflicting evidence and recommend an answer.
3. **Layer assets by signal-to-noise (critical).** Always push checks as far down the deterministic stack as possible:

   | Signal tier | Where it goes | Rule of thumb |
   |---|---|---|
   | **Executable check / probe** (highest ROI) | `policy.yaml` `probes:` (`regex_forbid` / `regex_require`, default `scope: changed_lines`) or `checks:` | Anything mechanically checkable (forbidden APIs, `console.log`, float money, unsafe patterns) MUST be a probe or test command, not prose. |
   | **L0 Hard Invariants** (auto-injected by `nexum context`) | Frontmatter `invariants:` in `rules/<topic>.md` | **3–5 crisp, testable bullets** (≤ 900 chars total per rule). Zero fluff or essays. |
   | **L1 Details & Golden Examples** (read on demand) | Body of `rules/<topic>.md` or `skills/<name>/SKILL.md` | Rationale, good vs bad code examples, domain review checklists. |
   | **Routing & Scope** | `policy.yaml` `rules:` | Populate `when.paths` + `when.keywords`, `require.{rules,skills,checks,tree_ignore,review}`, and `sdd` only for genuinely high-risk domains. |

4. **Write confirmed drafts & validate with Core.** Show intended paths and changes before writing. After confirmation, edit the team engineering repository, then **run both checks and report their output**:
   - `<plugin>/bin/nexum assets lint <asset-repo>` (must pass with 0 errors and stay within L0 character budget)
   - `<plugin>/bin/nexum policy explain --paths <sample-path> --query "<sample-query>"` (confirm the new rule, invariants, and probes route cleanly)

Keep one-off task details in task specs. Never put secrets or private customer data into shared assets. Local drafts require Git commit/tag before connected projects resolve them.
