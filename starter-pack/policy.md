# Policy

- Default to **Lite** for local, easy-to-review, easy-to-revert changes.
- Changes to money movement, authentication, data migrations or public APIs deserve a stricter
  SDD if the team has one, and an explicit user decision on the plan before code changes.
- Each acceptance criterion maps to a check: a test, a command, or (only when automation is
  impossible) a manual check with the person's name.
- For payment code, run the `payment-review` skill and the duplicate-callback test.
- When unsure whether a change is risky, ask the user rather than choosing the lighter path.
