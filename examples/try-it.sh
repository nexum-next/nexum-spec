#!/usr/bin/env bash
# Scripted walkthrough of what the Nexum Spec skills do under the hood.
# In real use you just talk to Claude Code / Codex; the agent runs these steps for you.
#   bash examples/try-it.sh            # uses a temp directory
#   KEEP=1 bash examples/try-it.sh     # keep the sandbox for inspection
set -euo pipefail

PLUGIN="$(cd "$(dirname "$0")/.." && pwd)"
nexum() { "${NEXUM_SPEC_BIN:-$PLUGIN/bin/nexum}" "$@"; }
SANDBOX="$(mktemp -d)"
[ -n "${KEEP:-}" ] || trap 'rm -rf "$SANDBOX"' EXIT
step() { printf '\n\033[1m== %s\033[0m\n' "$*"; }
gitq() { git -c core.hooksPath=/dev/null -c user.name=demo -c user.email=demo@example.com "$@"; }

step "1. A team pack is just a git repo (tagged v1.0.0)"
cp -R "$PLUGIN/examples/team-pack-acme" "$SANDBOX/team-pack-acme"
( cd "$SANDBOX/team-pack-acme" && gitq init -q -b main && gitq add -A && gitq commit -qm "acme pack" && gitq tag v1.0.0 )
echo "$SANDBOX/team-pack-acme"

step "2. An existing app repository"
cp -R "$PLUGIN/examples/todo-api" "$SANDBOX/app"
cd "$SANDBOX/app"
gitq init -q -b main && gitq add -A && gitq commit -qm "initial app"

step "3. setup (dry run, then write) — what the nexum-setup skill does"
nexum setup
nexum setup --write >/dev/null

step "4. connect the team pack and sync it (locked to a commit)"
node -e '
const fs=require("fs"); const p=".nexum/project.yaml";
fs.writeFileSync(p, fs.readFileSync(p,"utf8").replace("packs: []",
  "packs:\n  - id: acme\n    source: ../team-pack-acme\n    ref: v1.0.0"));'
nexum packs sync
nexum setup --write >/dev/null
gitq add -A && gitq commit -qm "adopt nexum spec"
nexum check

step "5. Route a small change: GET /todos?done=true filter"
nexum resolve --paths src/server.mjs,src/todos.mjs,test/
nexum new --title "Filter todos by done" --slug filter-done --paths src/server.mjs,src/todos.mjs,test/
TASK=$(ls .nexum/tasks | grep filter-done)
nexum standards list --paths src/server.mjs --query "error response"
nexum standards inject "$TASK" acme:api/error-format acme:testing/ac-naming >/dev/null

step "6. The agent writes a brief spec (Lite)"
cat > ".nexum/tasks/$TASK/spec.md" <<'MD'
# Filter todos by done

## 目标 (Goal)
Clients can list only completed or only open todos.

## 范围 (Scope)
- src/todos.mjs, src/server.mjs, test/

## 验收标准 (Acceptance Criteria)
- AC-01: WHEN GET /todos?done=true THE SYSTEM SHALL return only completed todos
- AC-02: WHEN done is not true/false THE SYSTEM SHALL respond 400 INVALID_INPUT

## 验证方式 (Verification)
- AC-01: cmd:test, test:AC-01
- AC-02: cmd:test, test:AC-02

## 计划 (Plan)
1. listTodos(filter) + query parsing in handler
2. tests per AC

## 开放问题 (Open Questions)
- 无
MD
nexum status "$TASK" implementing

step "7. Implement"
cat > src/todos.mjs <<'JS'
const todos = new Map();
let nextId = 1;

export function createTodo(title) {
  const todo = { id: nextId++, title, done: false };
  todos.set(todo.id, todo);
  return todo;
}

export function completeTodo(id) {
  const t = todos.get(id);
  if (t) t.done = true;
  return t;
}

export function listTodos(filter = {}) {
  const all = [...todos.values()];
  return filter.done === undefined ? all : all.filter((t) => t.done === filter.done);
}
JS
node -e '
const fs=require("fs"); const p="src/server.mjs"; let s=fs.readFileSync(p,"utf8");
s=s.replace("if (req.method === \x27GET\x27 && req.url === \x27/todos\x27) return send(res, 200, listTodos());",
`if (req.method === \x27GET\x27 && req.url.startsWith(\x27/todos\x27)) {
    const done = new URL(req.url, \x27http://x\x27).searchParams.get(\x27done\x27);
    if (done !== null && done !== \x27true\x27 && done !== \x27false\x27) {
      return send(res, 400, { error: { code: \x27INVALID_INPUT\x27, message: \x27done must be true or false\x27 } });
    }
    return send(res, 200, listTodos(done === null ? {} : { done: done === \x27true\x27 }));
  }`);
fs.writeFileSync(p,s);'
cat > test/filter.test.mjs <<'JS'
import test from 'node:test';
import assert from 'node:assert/strict';
import { createTodo, completeTodo, listTodos } from '../src/todos.mjs';
import { handler } from '../src/server.mjs';

function call(url) {
  let status, body;
  handler({ method: 'GET', url }, { setHeader() {}, set statusCode(s) { status = s; }, end(b) { body = JSON.parse(b); } }, {});
  return { status, body };
}

test('AC-01 returns only completed todos for done=true', () => {
  const a = createTodo('a'); createTodo('b'); completeTodo(a.id);
  assert.deepEqual(listTodos({ done: true }).map((t) => t.id), [a.id]);
  assert.ok(call('/todos?done=true').body.every((t) => t.done));
});

test('AC-02 rejects an invalid done value with INVALID_INPUT', () => {
  const r = call('/todos?done=maybe');
  assert.equal(r.status, 400);
  assert.equal(r.body.error.code, 'INVALID_INPUT');
});
JS

step "8. Verify — evidence comes from real command runs"
nexum verify "$TASK"
nexum status "$TASK" done

step "9. A billing change is routed to Strict by the team policy"
nexum resolve --paths src/billing/invoice.mjs
nexum new --title "Apply discount codes" --slug discount --paths src/billing/invoice.mjs
STRICT=$(ls .nexum/tasks | grep discount)
# The agent clarifies deeply and writes the full spec and plan (abridged here).
cat > ".nexum/tasks/$STRICT/spec.md" <<'MD'
# Apply discount codes

## 目标 (Goal)
Invoices can apply one percentage discount code without ever producing a negative total.

## 范围 (Scope)
- src/billing/invoice.mjs, test/

## 非目标 (Non-goals)
- Stacking several codes; fixed-amount discounts; persisting codes.

## 现状 (Current State)
- src/billing/invoice.mjs:1 `invoiceTotal(lines)` sums `qty * unitCents` in integer cents.

## 验收标准 (Acceptance Criteria)
- AC-01: WHEN a valid code of N% is applied THE SYSTEM SHALL reduce the total by N%, rounded down to whole cents
- AC-02: WHEN a code is unknown THE SYSTEM SHALL reject it with INVALID_DISCOUNT and leave the total unchanged
- AC-03: WHEN any discount is applied THE SYSTEM SHALL never return a total below 0

## 设计与决策 (Design & Decisions)
| # | 决策 | 备选 | 理由 |
|---|---|---|---|
| D-1 | Integer cents, round down | Floating point | Money must not drift |

## 风险与回退 (Risks & Rollback)
- Wrong rounding over-discounts; covered by AC-01 tests. Rollback: revert the commit, no data migration.

## 验证方式 (Verification)
- AC-01: cmd:test, test:AC-01
- AC-02: cmd:test, test:AC-02
- AC-03: cmd:test, test:AC-03

## 开放问题 (Open Questions)
- 无
MD
cat > ".nexum/tasks/$STRICT/plan.md" <<'MD'
# Plan · Apply discount codes

## 步骤 (Steps)
- [ ] S1 (AC-01, AC-03): failing tests first, then `applyDiscount(total, code)` with a floor at 0
- [ ] S2 (AC-02): unknown codes raise INVALID_DISCOUNT

## 回退点 (Rollback Points)
- Each step is one commit.
MD
set +e
nexum status "$STRICT" implementing
echo "(refused until a human approves the full spec and plan — exit $?)"
set -e

step "10. State of the repository"
nexum tasks --all
nexum check
echo
if [ -n "${KEEP:-}" ]; then echo "Done. Sandbox kept at $SANDBOX"; else echo "Done (sandbox removed; KEEP=1 to keep it)."; fi
