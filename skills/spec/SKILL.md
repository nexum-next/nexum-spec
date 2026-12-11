---
name: spec
description: Run or resume a development task with Nexum Spec, or connect a repository to team engineering assets. Use for spec-driven changes, task handover, or explicit Nexum setup.
---

# Spec

Use the selected SDD to develop the change and Nexum Core to record what happened. For routine edits, create a task only when the user asks for one.

Core is `<plugin>/bin/nexum` (`bin\nexum.cmd` on native Windows). The plugin root is two directories above this file. Send each request on stdin (`<command> --input -` with a heredoc), with `version: 1`; never write request files into a repository, they would count as code changes. See [Core protocol](../../docs/protocol.md) and `contracts/cli/<command>.request.schema.json` for exact fields. After start, send the task's home repository as `cwd` and use its returned IDs. On a Core error, follow the error code and preserve the task data; only Core writes the task's input, output and events.

## Run a task

1. **Discover.** Call `discover` with the relevant open repositories. A single repository is its own home. For multiple repositories, ask the user to confirm the home and pass every participating checkout to Core. Ask the user to open any missing directory. Legacy Harness tasks are read-only.
2. **Start or resume.** Keep an open Run across turns of the same conversation, including after asking for approval. In a new session, use `resume` for an existing task. Otherwise `prepare` with the requirement title, repository scope, planned paths when known, and the selected SDD. Default to the Lite entry returned by `discover`; deliberate alternatives may be team SDDs or an installed host entry such as Superpowers. Record who chose it and why. Give a third-party version only when the host can show it.
3. **Read the assets.** Open the returned baseline, Policy, relevant rules and Skills, and the selected SDD. Show every Policy hint to the user. When a hint asks for an approval or another SDD, say so and let the user decide before code changes, whichever SDD is running; then follow the SDD's decision points. Keep requirements and credentials out of task metadata; use an optional summary only with consent.
4. **Follow the SDD and record evidence.** Use these Core calls at the point the event happens, including re-registering changed artifacts.

   | Event | Core call |
   |---|---|
   | Spec, plan or review created or revised | `register` with repository-relative artifact paths |
   | User explicitly decides | `record approval.recorded` with the actual decision and person |
   | A check runs | `verify` with the real command or result source. Capture red and green for test-first work. Reuse the repository and check ID on reruns so the latest result supersedes the earlier one. |
   | A commit or PR status is observed | `record delivery.updated` with the actual repository and status |

   Keep program, CI, manual and agent evidence distinct. A conversation decision is informational. The selected SDD owns when to pause, and Harness owns formal gates.
5. **Hand over.** At completion, failure or abandonment, run `finalize` to produce `output.yaml`. Report each acceptance criterion with its evidence, outstanding checks, and delivery per repository. Shared task data belongs in the home repository's PR.

On `confirmation_required`, show the recorded and current engineering sources or commits and ask whether to keep or update before retrying. For late multi-repo delivery, `resume` with `reason: "backfill"`, record the observed delivery, and finalize in the home repository. Pass additional checkout `paths` when needed.

## Ground rules

- Never edit acceptance criteria or tests to make verification pass without a real fix.
- Never report your own impression as a program result; a self-check is an `agent` result.
- A recorded approval is a record, not a sign-off: do not present it as one.
- On `locked`, another session is writing the task: wait and retry. Never hand-write task files.

## Set up or convert

For an explicit setup request, get the team Git source and optional ref. Use `setup` to preview the resolved version and proposed changes. Apply with `write: true` after the user confirms the preview. Without a team source, tasks use the bundled Starter Pack, which the team can copy to its own Git repository.

For an explicit request to migrate internal 0.1.0 tasks, preview `convert`, then apply with `write: true` after confirmation. The old data remains available. For diagnostics, `check` returns an informational report.
