# team-pack-acme — reference team pack

A complete example of a Nexum Spec team pack for a small backend team ("Acme"). Copy it,
rename `id`, and replace the contents with your own; the structure and formats are exactly
what Nexum Spec 0.1 reads. For an empty starting point use `templates/pack/`.

| Kind | Asset | What it decides |
|---|---|---|
| Rule | `rules/no-secrets.md` | never commit secrets (read at the start of every task) |
| Standard | `api/error-format` | JSON error shape and status codes for HTTP handlers |
| Standard | `testing/ac-naming` | tests carry the acceptance-criterion id |
| Standard | `billing/money` | integer cents, basis points, one rounding, cap, `INVALID_DISCOUNT` |
| Skill | `skills/api-change` | steps for adding or changing an HTTP endpoint |
| Skill | `skills/billing-change` | steps for changing billing calculations; points to `billing/money` |
| Policy | `billing-strict` | `src/billing/**` needs at least Strict (plan approved before code) |
| Command | `no-console` | no `console.log` left in `src/` (runs on every verify) |
| Profile tuning | `lite: { tests: ac_traced }` | at Acme even Lite tasks trace every AC to a check |

See it at work: `examples/cases/discount-code/` (the same request with and without this
pack) and `bash examples/try-it.sh`. How to write your own: `docs/asset-guide.md`.
