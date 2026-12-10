---
name: api-change
description: Acme's checklist for adding or changing an HTTP endpoint — validation, error format, tests per AC, and backwards compatibility. Use when a task adds or modifies an API route.
---

# Acme — changing an HTTP endpoint

1. Validate input at the handler boundary; reject with 400 `INVALID_INPUT` (see standard `acme:api/error-format`).
2. Keep existing response fields; additive changes only unless the spec explicitly approves a breaking change.
3. One test per AC, named `AC-xx …`; include one failure-path test per endpoint.
4. Update the API section of the README when the contract changes.
