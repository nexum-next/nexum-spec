---
id: baseline
title: Baseline rules
invariants:
  - Never commit secrets, tokens or customer data; read secrets from environment variables.
  - Keep changes strictly inside the task scope; leave unrelated clean-ups for separate tasks.
  - Verify behaviour changes with appropriate automated tests or project checks and report real command results.
  - Call out any public interface, data schema, or persisted format change explicitly before delivery.
---

# Baseline rules

Read at the start of every task. Stricter domain rules win.

- Do not commit secrets, tokens or customer data; read secrets from environment variables.
- Keep changes inside the task's scope. Unrelated clean-ups go into their own task.
- Verify behaviour changes with appropriate automated tests or project checks (lint, type check, tests) and report real command results rather than impressions.
- Call out any public interface, data schema, or persisted format change explicitly before delivery.
