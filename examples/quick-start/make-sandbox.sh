#!/usr/bin/env bash
# Create a practice repository for docs/quick-start.md: a small Node HTTP app
# (examples/todo-api) as a fresh git repo with one commit, ready for "初始化".
#
#   bash examples/quick-start/make-sandbox.sh [target-dir]    (default: ./nexum-quick-start)
set -euo pipefail
HERE="$(cd "$(dirname "$0")" && pwd)"
TARGET="${1:-nexum-quick-start}"
if [ -e "$TARGET" ]; then echo "error: $TARGET already exists" >&2; exit 1; fi

cp -R "$HERE/../todo-api" "$TARGET"
cd "$TARGET"
git init -q -b main
git add -A
git -c user.name="quick-start" -c user.email="quick-start@example.invalid" -c core.hooksPath=/dev/null \
  commit -qm "initial app"
npm test --silent >/dev/null 2>&1 && echo "tests pass" || echo "warning: npm test failed; check Node.js >= 18"
echo "practice repository ready: $(pwd)"
