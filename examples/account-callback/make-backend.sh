#!/usr/bin/env bash
# Account-callback practice repository: a tiny Node backend whose provider callback books money
# on every delivery (the bug the task fixes).
set -euo pipefail
if [ "$#" -ne 1 ]; then
  printf 'Usage: %s <new repository directory>\n' "$0" >&2
  exit 2
fi
T="$1"
mkdir -- "$T"
cd -- "$T"
mkdir -p src/payments test
cat > package.json <<'J'
{ "name": "backend", "private": true, "type": "module", "scripts": { "test": "node --test" } }
J
cat > src/payments/callback.js <<'J'
// Provider callback for account top-ups. Called by the payment provider; may be retried.
const ledger = [];

export function onTopUpCallback({ txId, account, cents }) {
  if (!Number.isInteger(cents) || cents <= 0) return { status: 400, error: 'INVALID_AMOUNT' };
  ledger.push({ txId, account, cents });
  return { status: 200, booked: cents };
}

export function balance(account) {
  return ledger.filter((e) => e.account === account).reduce((s, e) => s + e.cents, 0);
}

export function resetLedger() { ledger.length = 0; }
J
cat > test/callback.test.mjs <<'J'
import test from 'node:test';
import assert from 'node:assert/strict';
import { onTopUpCallback, balance, resetLedger } from '../src/payments/callback.js';

test('books a top-up', () => {
  resetLedger();
  assert.equal(onTopUpCallback({ txId: 't1', account: 'a', cents: 500 }).status, 200);
  assert.equal(balance('a'), 500);
});
J
git init -q -b main
git -c user.name=dev -c user.email=dev@example.invalid -c core.hooksPath=/dev/null add -A
git -c user.name=dev -c user.email=dev@example.invalid -c core.hooksPath=/dev/null commit -qm "backend: top-up callback"
git remote add origin git@github.com:example/backend.git
echo "$T"
