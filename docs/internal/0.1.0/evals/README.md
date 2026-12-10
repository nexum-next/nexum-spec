# Skill evals

Deterministic behaviour (policy floors, approvals, evidence, packs) is covered by `npm test`.
These evals cover what only an agent can get wrong: routing, profile choice, phase discipline,
and coexistence with other workflow skills. Run them before every release and after a
Superpowers or host upgrade.

## How to run

1. `bash examples/try-it.sh` with `KEEP=1` to get a sandbox app with the example team pack,
   or use any repository after `nexum setup --write`.
2. Start a fresh agent session with the plugin loaded:
   - Claude Code: `claude --plugin-dir /path/to/nexum-spec`
   - Codex: `codex plugin marketplace add /path/to/nexum-spec && codex plugin add nexum-spec@nexum-spec`
3. Send the scenario prompt verbatim. Grade every "must" line; a scenario passes only if all
   pass. Record host, model, plugin version, Superpowers version (or "none") and results in
   `evals/results/<date>.md`.

Run each scenario in both hosts, and the `superpowers-*` ones with and without Superpowers.
