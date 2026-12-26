---
name: tdd-verification
description: Drive behavior changes with focused failing tests first, minimal implementation, and clean verification reporting.
kinds: [coding]
load_mode: always
---

# TDD & Deterministic Verification

1. For every new behavior or bug fix, identify or write the smallest automated test that reproduces the requirement or defect first.
2. Implement the minimal production change required to make the test pass without altering unrelated code.
3. Run the targeted test suite first, then run the repository's fast/full verification commands before completing.
4. Report exact commands and outcomes; never claim tests passed without running them.
