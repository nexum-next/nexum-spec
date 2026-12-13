#!/usr/bin/env bash
# Scripted walkthrough of what the Nexum Spec skills do under the hood, on the account-callback
# case: a team engineering repository, a backend and a frontend. In real use you talk to Codex or
# Claude Code; the agent makes these Core calls for you.
#   bash examples/try-it.sh            # temp sandbox
#   KEEP=1 bash examples/try-it.sh     # keep the sandbox for inspection
set -euo pipefail

PLUGIN="$(cd "$(dirname "$0")/.." && pwd)"
NEXUM="${NEXUM_SPEC_BIN:-$PLUGIN/bin/nexum}"
SANDBOX="$(mktemp -d)"
[ -n "${KEEP:-}" ] || trap 'rm -rf "$SANDBOX"' EXIT
export NEXUM_SPEC_CACHE="$SANDBOX/cache" GIT_CONFIG_GLOBAL=/dev/null
export GIT_AUTHOR_NAME=demo GIT_AUTHOR_EMAIL=demo@example.invalid GIT_COMMITTER_NAME=demo GIT_COMMITTER_EMAIL=demo@example.invalid
step() { printf '\n\033[1m== %s\033[0m\n' "$*"; }
gitq() { git -c core.hooksPath=/dev/null "$@"; }
# call <command> <json>: run Core, print the response, fail unless ok
call() {
  local out; out="$("$NEXUM" "$1" --json "$2")" || true
  printf '%s\n' "$out" | head -n "${LINES_SHOWN:-25}"
  printf '%s' "$out" | grep -q '"ok": true' || { echo "!! $1 failed"; exit 1; }
  LAST="$out"
}
field() { printf '%s' "$LAST" | sed -n "s/.*\"$1\": \"\([^\"]*\)\".*/\1/p" | head -1; }

step "1. The team's engineering assets: the Starter Pack, tagged v1.0.0"
cp -R "$PLUGIN/starter-pack" "$SANDBOX/team-engineering"
( cd "$SANDBOX/team-engineering" && gitq init -q -b main && gitq add -A && gitq commit -qm "team engineering" && gitq tag v1.0.0 )

step "2. Two business repositories"
bash "$PLUGIN/examples/account-callback/make-backend.sh" "$SANDBOX/backend" >/dev/null
mkdir -p "$SANDBOX/frontend" && ( cd "$SANDBOX/frontend" && echo '<template/>' > Pay.vue && gitq init -q -b main && gitq add -A && gitq commit -qm init && gitq remote add origin git@github.com:example/frontend.git )
cd "$SANDBOX/backend"

step "3. setup: connect the team assets (dry run, then write)"
LINES_SHOWN=12 call setup '{"version":1,"engineering":{"repository":"../team-engineering","ref":"v1.0.0"}}'
LINES_SHOWN=5 call setup '{"version":1,"engineering":{"repository":"../team-engineering","ref":"v1.0.0"},"write":true}'
gitq add -A && gitq commit -qm "connect team engineering"
cat .harness/config.yaml

step "4. discover: repositories and SDDs"
LINES_SHOWN=40 call discover "{\"version\":1,\"paths\":[\"$SANDBOX/frontend\"]}"

step "5. prepare: the user confirmed backend as the home repository; native workflow (Lite SDD) by default"
LINES_SHOWN=8 call prepare "{\"version\":1,\"requirement\":{\"title\":\"Top-up callback idempotency\",\"external_id\":\"REQ-142\"},
  \"home_repo\":\"backend\",\"repositories\":[{\"path\":\".\"},{\"path\":\"$SANDBOX/frontend\"}],
  \"sdd\":{\"source\":\"third_party\",\"name\":\"native\",\"entry\":\"host:native\",\"selected_by\":\"agent\",\"reason\":\"default native workflow\"},
  \"planned_paths\":[{\"repo_id\":\"backend\",\"path\":\"src/payments/callback.js\"}],\"host\":{\"name\":\"codex\"}}"
TASK="$(field task_id)"
printf '%s' "$LAST" | grep -o '"message": "policy[^"]*"' || true
echo "task: $TASK"

step "6. The agent writes the Lite spec and a failing test, and registers the spec"
ART=".harness/tasks/$TASK/artifacts"
mkdir -p "$ART" && cat > "$ART/spec.md" <<'MD'
# Top-up callback idempotency
## Goal
A provider callback retried with the same txId books money once.
## Acceptance criteria
- AC-01: WHEN the same txId arrives twice THE SYSTEM SHALL book it once and answer the same
## Verification
- AC-01: test "AC-01 duplicate callback books once"
MD
cat > test/duplicate.test.mjs <<'JS'
import test from 'node:test';
import assert from 'node:assert/strict';
import { onTopUpCallback, balance, resetLedger } from '../src/payments/callback.js';
test('AC-01 duplicate callback books once', () => {
  resetLedger();
  const a = onTopUpCallback({ txId: 'dup', account: 'a', cents: 700 });
  const b = onTopUpCallback({ txId: 'dup', account: 'a', cents: 700 });
  assert.equal(balance('a'), 700);
  assert.deepEqual(b, a);
});
JS
LINES_SHOWN=4 call register "{\"version\":1,\"task_id\":\"$TASK\",\"artifacts\":[{\"repo_id\":\"backend\",\"path\":\"$ART/spec.md\",\"title\":\"Spec\"}]}"

step "7. verify fails before the fix (recorded, not hidden)"
LINES_SHOWN=12 call verify "{\"version\":1,\"task_id\":\"$TASK\",\"checks\":[{\"id\":\"duplicate-callback\",\"repo_id\":\"backend\",\"command\":\"node --test test/duplicate.test.mjs\"}]}"

step "8. The Codex session ends; Claude Code resumes the task (a new Run, retry_of the first)"
LINES_SHOWN=10 call resume "{\"version\":1,\"task_id\":\"$TASK\",\"paths\":[\"$SANDBOX/frontend\"],\"host\":{\"name\":\"claude-code\"}}"
cat > src/payments/callback.js <<'JS'
// Provider callback for account top-ups. Called by the payment provider; may be retried.
const ledger = [];
const results = new Map();

export function onTopUpCallback({ txId, account, cents }) {
  if (!Number.isInteger(cents) || cents <= 0) return { status: 400, error: 'INVALID_AMOUNT' };
  if (results.has(txId)) return results.get(txId);
  ledger.push({ txId, account, cents });
  const result = { status: 200, booked: cents };
  results.set(txId, result);
  return result;
}

export function balance(account) {
  return ledger.filter((e) => e.account === account).reduce((s, e) => s + e.cents, 0);
}

export function resetLedger() { ledger.length = 0; results.clear(); }
JS
echo '<template>paid</template>' > "$SANDBOX/frontend/Pay.vue"
LINES_SHOWN=12 call verify "{\"version\":1,\"task_id\":\"$TASK\",\"checks\":[
  {\"id\":\"duplicate-callback\",\"repo_id\":\"backend\",\"command\":\"node --test test/duplicate.test.mjs\"},
  {\"id\":\"payment-review\",\"repo_id\":\"backend\",\"agent\":{\"result\":\"passed\",\"note\":\"payment-review skill: idempotent, integer cents\"}}]}"

step "9. Deliveries: backend PR open, frontend not committed yet; finalize writes output.yaml"
LINES_SHOWN=3 call record "{\"version\":1,\"task_id\":\"$TASK\",\"type\":\"delivery.updated\",\"data\":{\"repo_id\":\"backend\",\"status\":\"pr_open\",\"pr\":\"https://github.com/example/backend/pull/142\"}}"
LINES_SHOWN=3 call finalize "{\"version\":1,\"task_id\":\"$TASK\",\"paths\":[\"$SANDBOX/frontend\"]}"
cat ".harness/tasks/$TASK/output.yaml"
ls ".harness/tasks/$TASK/runs"

step "10. check: a report, never a gate"
LINES_SHOWN=60 call check '{"version":1}'

step "11. output.yaml is rebuilt from the events, byte for byte"
cp ".harness/tasks/$TASK/output.yaml" "$SANDBOX/output.before"
rm ".harness/tasks/$TASK/output.yaml"
LINES_SHOWN=2 call finalize "{\"version\":1,\"task_id\":\"$TASK\",\"rebuild\":true}"
cmp "$SANDBOX/output.before" ".harness/tasks/$TASK/output.yaml" && echo "identical"
echo
if [ -n "${KEEP:-}" ]; then echo "Done. Sandbox kept at $SANDBOX"; else echo "Done (sandbox removed; KEEP=1 to keep it)."; fi
