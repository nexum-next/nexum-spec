# Case: the same request, with and without the team's money standard

Request, in both runs: **"用 spec 做 / 用 Strict 做：账单支持 10% 折扣码，改 src/billing/invoice.mjs"**
on `examples/todo-api`. Both runs: Codex CLI 0.172.0, nexum-spec 0.1.0 installed as a plugin,
the user approved the plan in one sentence, 2026-12-08. Files here are the real outputs.

| | `without-team-pack/` | `with-team-pack/` (`examples/team-pack-acme`) |
|---|---|---|
| Why Strict | the user asked for Strict | policy `billing-strict` raised it automatically |
| Standards injected | none available | `acme:billing/money`, `acme:testing/ac-naming` |
| Unknown code | silently ignored, full price (agent's own choice) | rejected with `INVALID_DISCOUNT`, invoice unchanged (standard) |
| Discount larger than subtotal | not addressed | capped: total is 0, never negative (standard) |
| Rate | 90% of subtotal | 1000 basis points (standard) |
| Rounding | once on the payable amount | once on the discount, on the subtotal (standard, quoted verbatim in Design & Decisions) |
| Verification | 5 ACs pass, independent review pass | 5 ACs pass, independent review pass |

Both implementations are reasonable; only the second is **Acme's** implementation. The
difference comes from one 25-line standard and one policy in the team pack, with no extra
question to the developer: the agent picked the standard from the index by its description,
recorded its version in `contract.json` (`capabilities.standards`), and the reviewer checked
the code against it.

Reproduce: follow `docs/quick-start.md` on the practice repository, then connect
`examples/team-pack-acme` as in `docs/team-pack-quick-start.md` and repeat the request.
Agent output varies between runs; the standard-driven behaviour (error code, cap, basis
points, single rounding) is what should stay the same.
