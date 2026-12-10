# Standards

A standard records **one decided way of doing one thing** in your codebase: an error format,
how money is calculated, how migrations are written. Agents pick standards from
`index.yml` by their one-line description, inject the relevant ones into a task, and the
task records which version it used.

## Template — copy to `standards/<area>/<name>.md` and add it to `index.yml`

~~~markdown
# <Title: the decision, e.g. "Money is integer cents">

<The rule in one or two sentences.>

- <Concrete requirement.>
- <Concrete requirement.>

Example:
```<lang>
<a short correct example, or a file:line reference to one in the codebase>
```

Not this: <the common wrong way, one line>.

Why: <the reason — the bug, incident or constraint behind it.>
~~~

Good standards are under 40 lines, cover one topic, and are true today. Leave out what a
linter or formatter already enforces.
