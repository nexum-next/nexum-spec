# Policy

- Default to **Lite** for local, easy-to-review, easy-to-revert changes.
- Billing code (`src/billing/**`) moves money: use **Strict**. The user decides on the spec and
  plan before code changes, every acceptance criterion has test-first evidence, and someone who
  did not write the code reviews it.
- Billing changes pass `billing-tests` (the project's test suite) and `no-console` (no
  `console.log` in `src`), and follow the `billing-change` skill.
- Each acceptance criterion maps to a check: a test, a command, or (only when automation is
  impossible) a manual check with the person's name.
- When unsure whether a change is risky, ask the user rather than choosing the lighter path.
