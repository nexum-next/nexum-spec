---
id: security
title: Application Security & Isolation Rules
severity: mandatory
applies_to: [coding, review]
invariants:
  - Never hardcode secrets, tokens, or credentials; read them from approved environment or vault bindings.
  - Never construct shell commands via string interpolation with untrusted input; use parameterized argv execution.
  - Enforce authorization, path-traversal guards, and secret redaction on every external boundary.
---

# Application Security & Isolation Rules

Applies to authentication, authorization, filesystem access, command execution, and outbound telemetry.

- Reject `..` traversal, symlinks outside approved roots, and arbitrary command flags on all file and process boundaries.
- Scrub private keys, bearer tokens, DSN passwords, and API keys before logging or uploading artifacts.
