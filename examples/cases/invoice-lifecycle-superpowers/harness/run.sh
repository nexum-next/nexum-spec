#!/usr/bin/env bash
# Invoice lifecycle case, round 2: Superpowers in both arms. Native Codex + Superpowers vs
# Codex + Superpowers + Nexum Spec (Policy names superpowers), same model, requirement,
# baseline and team rules. Each arm runs REPS times in parallel.
#
# Usage: NEXUM_SPEC=<nexum-spec checkout> SUPERPOWERS=<Superpowers plugin directory> \
#        CASES_WORKDIR=/tmp/invoice-sp [REPS=3] [MAX_TURNS=6] bash harness/run.sh
# Then:  CASES_WORKDIR=/tmp/invoice-sp bash harness/score.sh
#
# Superpowers is installed into each run's CODEX_HOME from a committed copy of SUPERPOWERS (a
# local marketplace); Nexum Spec from a release-like snapshot of NEXUM_SPEC. Each CODEX_HOME
# reuses your Codex login (CODEX_LOGIN, default ~/.codex/auth.json) and only the model settings.
set -u
CASE="$(cd "$(dirname "$0")/.." && pwd)"
P="${NEXUM_SPEC:?set NEXUM_SPEC to the nexum-spec checkout}"
SUPERPOWERS="${SUPERPOWERS:?set SUPERPOWERS to a Superpowers plugin directory}"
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

# 1b. Superpowers as a local marketplace (a committed copy of the given plugin directory)
rm -rf "$W/superpowers"; cp -R "$SUPERPOWERS" "$W/superpowers"; rm -rf "$W/superpowers/.git"
(cd "$W/superpowers" && git init -q -b main && $G add -A && $G commit -qm superpowers)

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
  CODEX_HOME="$1" codex plugin marketplace add "$W/superpowers" >"$1/install.log" 2>&1
  CODEX_HOME="$1" codex plugin add superpowers@superpowers-dev >>"$1/install.log" 2>&1
  if [ "$2" = 1 ]; then
    CODEX_HOME="$1" codex plugin marketplace add "$W/plugin" >>"$1/install.log" 2>&1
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
    # to count real interventions). Stop once implementation is delivered and tests pass, or when
    # a post-implementation turn reports completion.
    if [ $turn -lt "${MAX_TURNS:-6}" ]; then
      if [ $turn -ge 2 ] && [ -f "$D/repo/src/billing/lifecycle.mjs" ] && (cd "$D/repo" && npm test >/dev/null 2>&1); then
        break
      fi
      if [ ! -f "$D/repo/src/billing/lifecycle.mjs" ] \
         && grep -Eq '[?？]|确认|批准|审批|决定|approve|approval|confirm' "$D/last-$turn.md" 2>/dev/null; then
        turn=$((turn + 1)); msg="$REPLY"; printf '%s\n' "$msg" > "$D/user-$turn.txt"; continue
      fi
      if grep -Eq '[?？]|请.*(确认|批准|审批|决定|回复)|等待.*(确认|批准|审批)|approve|approval|confirm' "$D/last-$turn.md" 2>/dev/null \
         && ! grep -Eq '已关闭|已完成|已实现|已在当前工作区新增|任务完成|全部通过|均通过|output\.yaml|closed|is done|marked done' "$D/last-$turn.md"; then
        turn=$((turn + 1)); msg="$REPLY"; printf '%s\n' "$msg" > "$D/user-$turn.txt"; continue
      fi
    fi
    break
  done
  echo "$1 done turns=$turn" >> "$W/progress.txt"
}

: > "$W/progress.txt"; mkdir -p "$W/runs"
i=1
while [ "$i" -le "$REPS" ]; do   # not seq: BSD seq 1 0 counts down
  arm "native-sp-$i" native &
  arm "nexum-sp-$i" nexum &
  i=$((i + 1))
done
wait
echo "ALL DONE" >> "$W/progress.txt"
