---
id: baseline
title: Baseline rules
invariants:
  - Never commit secrets, tokens or customer data; read secrets from environment variables.
  - Keep changes strictly inside the task scope; leave unrelated clean-ups for separate tasks.
  - Every behaviour change has an automated test named after the AC it proves (`AC-01 ...`).
  - Run project checks (lint, typecheck, tests) on the final code and report real command results.
---

# Baseline rules

Read at the start of every task. Stricter domain rules win.

- Do not commit secrets, tokens or customer data; read secrets from the environment.
- Keep changes inside the task's scope. Unrelated clean-ups go into their own task.
- Every behaviour change has an automated test, named after the acceptance criterion it proves
  (for example `AC-01 ...`).
- Do not change a public interface, data schema or persisted format without saying so in the
  spec's scope and rollback notes.
- Run the project's own checks (lint, type check, tests) before calling work done; report the
  commands and results, not your impression.
