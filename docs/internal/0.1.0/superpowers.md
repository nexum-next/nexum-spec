# Working with Superpowers

Nexum Spec does not depend on Superpowers. It ships built-in practice guidance in each phase
skill. When a user already has Superpowers installed, Strict tasks can use its practices while
Nexum Spec keeps control of routing, artifacts and evidence.

## Who owns what

| Concern | Owner |
|---|---|
| Routing, profile, approval gate, artifacts location, evidence | Nexum Spec |
| Dialogue technique for deep clarification, plan writing, TDD, debugging, code review | Superpowers (if available and `practices=superpowers`), otherwise Nexum Spec built-ins |

## How the precedence works

Superpowers' own bootstrap states that user instructions (CLAUDE.md, AGENTS.md) take
precedence over its skills. `nexum setup` writes a managed block into both files that says:

- the task contract's profile overrides any workflow skill's default process;
- Lite tasks do not enter brainstorming, writing-plans, worktrees or subagent development;
- spec/plan/review are written only to the task directory, never `docs/superpowers/`.

Each phase skill repeats the relevant override when it hands work to a Superpowers skill
(e.g. "write the outcome into spec.md; its user-review step is the Nexum approval; stop after
the spec").

## Version drift

Superpowers updates through the host's plugin manager (the official marketplace updates it
automatically). Nexum Spec does not pin it. If a referenced skill is renamed or removed, the
phase skills fall back to their built-in guidance — no task state depends on Superpowers.
Release checks run the evals in `evals/` against the current Superpowers release.

## When Superpowers is not wanted

Create tasks with the default `--practices builtin` (the default). Nothing else changes.
