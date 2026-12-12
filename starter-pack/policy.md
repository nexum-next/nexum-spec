# Policy

- Default to **Lite** for local, easy-to-review, easy-to-revert changes.
- Changes to money movement, authentication, data migrations or public APIs use **Superpowers**
  (installed from the host's plugin marketplace) or the team's own SDD: an explicit user
  decision on the design before code changes, test-first evidence for every acceptance
  criterion, and an independent review.
- Each acceptance criterion maps to a check: a test, a command, or (only when automation is
  impossible) a manual check with the person's name.
- For payment code, run the `payment-review` skill and the duplicate-callback test.
- When unsure whether a change is risky, ask the user rather than choosing the lighter path.
