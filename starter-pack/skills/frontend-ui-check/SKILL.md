---
name: frontend-ui-check
description: Verify UI changes obey design tokens, responsive layout, accessibility labels, and clean state transitions.
kinds: [coding, review]
load_mode: on-demand
---

# Frontend UI Quality Check

1. Use semantic design tokens exclusively; avoid hardcoded hex/rgb colors or ad-hoc spacing values.
2. Ensure interactive controls have accessible labels, keyboard focus states, and explicit loading/empty/error states.
3. Verify narrow-viewport and desktop layouts do not overflow or clip primary actions.
4. Keep pure UI logic testable in headless unit tests alongside build verification.
