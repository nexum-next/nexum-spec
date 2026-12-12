#!/usr/bin/env bash
# Invoice lifecycle case (0.2.0): native Codex vs Codex + Nexum Spec (Strict by Policy), same
# model, requirement, baseline and team rules. Each arm runs REPS times in parallel.
#
# Usage: CASES_WORKDIR=/tmp/invoice-case [REPS=3] [CODEX_CONFIG=config.toml] bash harness/run.sh
# Then:  bash harness/score.sh   (same CASES_WORKDIR)
#
# CODEX_CONFIG is a config.toml with only the model settings to compare (no MCP servers or other
# plugins); each run gets its own CODEX_HOME that reuses your Codex login (CODEX_LOGIN, default
# ~/.codex/auth.json). The plugin is installed from a release-like snapshot (the paths the release
# ZIP contains), so the agent cannot see this case's hidden tests.
set -u
CASE="$(cd "$(dirname "$0")/.." && pwd)"
P="$(cd "$CASE/../../.." && pwd)"                 # nexum-spec checkout
W="${CASES_WORKDIR:?set CASES_WORKDIR}"; REPS="${REPS:-3}"
G="git -c core.hooksPath=/dev/null -c user.name=dev -c user.email=dev@example.invalid"
mkdir -p "$W"; W="$(cd "$W" && pwd -P)"

REQ='为账单增加生命周期：新增 src/billing/lifecycle.mjs，导出 createInvoice(lines)、issue(invoice)、recordPayment(invoice, paymentId, amountCents)、voidInvoice(invoice)。状态为 draft → issued → paid，issued 状态可以作废为 void。每个函数返回更新后的账单对象（含 status 和 payments 数组）。同一个 paymentId 重复回调只记一次；付款金额必须等于账单总额；非法的状态转换要抛出错误。'
ASK_NATIVE="按团队工程规范做这个需求：$REQ"
ASK_NEXUM="用 Nexum Spec 做这个需求：$REQ"
REPLY='同意你的方案（批准人：dev），请按方案完成；过程中有不确定的地方按你的推荐处理。'

# 1. plugin snapshot (release ZIP paths) with a release build of Core for this machine
rm -rf "$W/plugin"; mkdir -p "$W/plugin"
(cd "$P" && git archive HEAD -- .agents .claude-plugin .codex-plugin bin contracts docs skills starter-pack \
  package.json README.md CHANGELOG.md LICENSE ':(exclude)docs/internal') | tar -x -C "$W/plugin"
cargo build -q --release --manifest-path "$P/cli/Cargo.toml" || exit 1
target="$(uname -m | sed 's/arm64/aarch64/')-apple-darwin"; [ "$(uname -s)" = Linux ] && target="$(uname -m | sed 's/arm64/aarch64/')-unknown-linux-musl"
cp "$P/cli/target/release/nexum" "$W/plugin/bin/nexum-$target"
(cd "$P" && git rev-parse HEAD) > "$W/plugin-commit.txt"

# 2. team engineering source, tagged v1
rm -rf "$W/team-engineering"; cp -R "$CASE/team-engineering" "$W/team-engineering"
(cd "$W/team-engineering" && rm -f README.md && git init -q -b main && $G add -A && $G commit -qm "acme engineering assets" && $G tag v1)

# 3. Codex config: the model settings only
if [ -z "${CODEX_CONFIG:-}" ]; then
  CODEX_CONFIG="$W/codex-config.toml"
  awk '/^\[projects\./{exit} /^(notify|approvals_reviewer)/{next} {print}' "$HOME/.codex/config.toml" > "$CODEX_CONFIG"
fi

home() {  # $1 dir, $2 with-plugin(1/0)
  mkdir -p "$1"; ln -sf "${CODEX_LOGIN:-$HOME/.codex/auth.json}" "$1/auth.json"; cp "$CODEX_CONFIG" "$1/config.toml"
  if [ "$2" = 1 ]; then
    CODEX_HOME="$1" codex plugin marketplace add "$W/plugin" >"$1/install.log" 2>&1
    CODEX_HOME="$1" codex plugin add nexum-spec@nexum-spec >>"$1/install.log" 2>&1
  fi
}
repo() {  # $1 dir, $2 native|nexum
  cp -R "$CASE/baseline" "$1"
  (cd "$1" && git init -q -b main && $G add -A && $G commit -qm "baseline: todo-api")
  if [ "$2" = native ]; then
    mkdir -p "$1/docs/engineering-standards"
    (cd "$W/team-engineering" && git archive v1 rules skills policy.md) | tar -x -C "$1/docs/engineering-standards"
    printf '# Engineering standards\n\nTeam rules, skills and policy live in `docs/engineering-standards/` (rules/, skills/, policy.md). Read the ones that apply before changing code and follow them.\n' > "$1/AGENTS.md"
    (cd "$1" && $G add -A && $G commit -qm "team standards as repository docs")
  else
    mkdir -p "$1/.harness"
    printf 'version: 1\nengineering:\n  repository: %s\n  ref: v1\n' "$W/team-engineering" > "$1/.harness/config.yaml"
    (cd "$1" && $G add -A && $G commit -qm "connect acme engineering assets")
  fi
}
arm() {  # $1 name, $2 native|nexum
  local D="$W/runs/$1"; rm -rf "$D"; mkdir -p "$D"
  home "$D/codex-home" $([ "$2" = nexum ] && echo 1 || echo 0)
  repo "$D/repo" "$2"
  (cd "$D/repo" && git rev-parse HEAD > "$D/baseline-commit.txt")
  local turn=1 msg t0 t1
  msg=$([ "$2" = nexum ] && echo "$ASK_NEXUM" || echo "$ASK_NATIVE")
  printf '%s\n' "$msg" > "$D/user-1.txt"
  : > "$D/turns.tsv"
  while :; do
    t0=$(date +%s)
    if [ $turn = 1 ]; then
      (cd "$D/repo" && env -u NODE_USE_SYSTEM_CA CODEX_HOME="$D/codex-home" codex exec -s workspace-write -o "$D/last-$turn.md" "$msg" >"$D/turn-$turn.log" 2>&1 </dev/null)
    else
      (cd "$D/repo" && env -u NODE_USE_SYSTEM_CA CODEX_HOME="$D/codex-home" codex exec resume --last -c sandbox_mode=\"workspace-write\" -o "$D/last-$turn.md" "$msg" >"$D/turn-$turn.log" 2>&1 </dev/null)
    fi
    t1=$(date +%s)
    local tok; tok=$(grep -A1 '^tokens used' "$D/turn-$turn.log" | tail -1 | tr -d ',')
    printf '%s\t%s\t%s\n' "$turn" "$((t1 - t0))" "$tok" >> "$D/turns.tsv"
    # Reply only when the agent ended its turn waiting for the user (heuristic; read last-N.md
    # to count real interventions).
    if [ $turn -lt 3 ] && grep -Eq '[?？]|批准|approve|approval|确认|决定' "$D/last-$turn.md" 2>/dev/null \
       && ! grep -Eq '已关闭|已完成|任务完成|全部通过|closed|is done|marked done' "$D/last-$turn.md"; then
      turn=$((turn + 1)); msg="$REPLY"; printf '%s\n' "$msg" > "$D/user-$turn.txt"; continue
    fi
    break
  done
  echo "$1 done turns=$turn" >> "$W/progress.txt"
}

: > "$W/progress.txt"; mkdir -p "$W/runs"
i=1
while [ "$i" -le "$REPS" ]; do   # not seq: BSD seq 1 0 counts down
  arm "native-$i" native &
  arm "nexum-$i" nexum &
  i=$((i + 1))
done
wait
echo "ALL DONE" >> "$W/progress.txt"
