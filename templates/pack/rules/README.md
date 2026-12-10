# Must-follow rules

Each `*.md` file here (except this README) is listed in every connected project's AGENTS.md /
CLAUDE.md managed block and read at the start of every task, Lite or Strict. Keep them few
(a handful), short (under 10 lines) and non-negotiable. Anything that only applies in some
situations belongs in `standards/` instead, where agents load it on demand.

A rule earns its place when breaking it is never acceptable and the agent cannot infer it
from the code: secrets handling, licensing, data residency, "never edit generated files".

## Template — copy to `rules/<kebab-name>.md`

```markdown
# <Imperative title, e.g. "Never commit secrets">

- <The rule, one line each. What to do or never do.>
- <Where it applies, if not everywhere.>

Why: <one sentence — the consequence of breaking it.>
```
