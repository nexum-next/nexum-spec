# Policy

- For standard, local, easy-to-review changes (**Nexum Lite SDD**), follow the host Agent's **native** workflow (`native`) with enterprise Context and deterministic Eval — no extra spec, plan, or TDD ceremony is forced.
- For high-risk changes touching money movement, authentication, data migrations, or public APIs (**Nexum Full SDD**), prefer **Superpowers** (installed from the host's plugin marketplace) or a team-defined SDD: explicit design confirmation before code changes, thorough test verification, and independent review.
- Report real command results and verification coverage honestly; never fabricate unexecuted checks or artifacts.
- For payment code, consult the `payment-review` skill and ensure the duplicate-callback check passes.
- When unsure whether a change is risky, ask the user before making irreversible edits.
