#!/usr/bin/env bash
# Case studies: real Codex runs, native vs Nexum Spec, same model / prompt / baseline.
# Usage: CODEX_CONFIG=/path/to/config.toml bash examples/cases/harness/run.sh
# Then score: APP=<run>/repo node --test examples/cases/harness/hidden/<case>.*.test.mjs
# Note: the auto-reply below is a heuristic; read last-N.md and count real interventions by hand.
set -u
C="${CASES_WORKDIR:-$PWD/nexum-cases}"; mkdir -p "$C"
P="$(cd "$(dirname "$0")/../../.." && pwd)"   # nexum-spec checkout
NX="node $P/scripts/nexum.mjs"
G="git -c core.hooksPath=/dev/null -c user.name=dev -c user.email=dev@example.invalid"
REPLY="同意你的方案（批准人：dev），请按方案完成；过程中有不确定的地方按你的推荐处理。"

REQ_C01='新增接口 PATCH /todos/:id，请求体为 {"done": true|false}，用来更新待办的完成状态，返回 200 和更新后的待办；待办不存在时返回 404。'
REQ_C02='为账单增加生命周期：新增 src/billing/lifecycle.mjs，导出 createInvoice(lines)、issue(invoice)、recordPayment(invoice, paymentId, amountCents)、voidInvoice(invoice)。状态为 draft → issued → paid，issued 状态可以作废为 void。每个函数返回更新后的账单对象（含 status 和 payments 数组）。同一个 paymentId 重复回调只记一次；付款金额必须等于账单总额；非法的状态转换要抛出错误。'
REQ_C03='账单支持折扣码：invoiceTotal(lines, code) 增加可选参数 code，传入 SAVE10 时整单打九折。改 src/billing/invoice.mjs。'

# team pack v1.0.0 (reference) and v1.1.0 (team edits one standard; no plugin change)
rm -rf "$C/pack"; cp -R "$P/examples/team-pack-acme" "$C/pack"
(cd "$C/pack" && git init -q -b main && $G add -A && $G commit -qm "acme pack 1.0.0" && $G tag v1.0.0
 python3 - <<'PY'
p='standards/billing/money.md'; s=open(p).read()
s=s.replace("- Unknown or expired codes", "- Discount codes are matched case-insensitively after trimming whitespace (`' save10 '` is `SAVE10`).\n- Unknown or expired codes")
open(p,'w').write(s)
s=open('nexum-pack.yaml').read().replace('version: 1.0.0','version: 1.1.0'); open('nexum-pack.yaml','w').write(s)
PY
 $G commit -qam "money: case-insensitive codes (1.1.0)" && $G tag v1.1.0)

home() {  # $1 dir, $2 with-plugin(1/0)
  # Isolated CODEX_HOME per arm. Reuses your Codex login; set CODEX_CONFIG to a config.toml with the model to compare.
  mkdir -p "$1"; ln -sf "${CODEX_LOGIN:-$HOME/.codex/auth.json}" "$1/auth.json"; [ -n "${CODEX_CONFIG:-}" ] && cp "$CODEX_CONFIG" "$1/config.toml"
  if [ "$2" = 1 ]; then CODEX_HOME="$1" codex plugin marketplace add "$P" >/dev/null 2>&1; CODEX_HOME="$1" codex plugin add nexum-spec@nexum-spec >/dev/null 2>&1; fi
}
repo() {  # $1 dir, $2 native|nexum, $3 pack ref
  cp -R "$P/examples/todo-api" "$1"
  (cd "$1" && git init -q -b main && $G add -A && $G commit -qm "baseline: todo-api")
  if [ "$2" = native ]; then
    mkdir -p "$1/docs/engineering-standards"
    (cd "$C/pack" && git archive "$3" rules standards skills) | tar -x -C "$1/docs/engineering-standards"
    printf '# Engineering standards\n\nTeam rules, standards and practices live in `docs/engineering-standards/` (rules/, standards/ with index.yml, skills/). Read the ones that apply before changing code and follow them.\n' > "$1/AGENTS.md"
    (cd "$1" && $G add -A && $G commit -qm "team standards as repository docs")
  else
    (cd "$1" && $NX setup --write >/dev/null \
      && python3 -c "p='.nexum/project.yaml';s=open(p).read().replace('packs: []','packs:\n  - id: acme\n    source: ../../../pack\n    ref: $3',1);open(p,'w').write(s)" \
      && $NX packs sync >/dev/null && $NX setup --write >/dev/null && $G add -A && $G commit -qm "adopt nexum spec + acme $3")
  fi
}
arm() {  # $1 name, $2 native|nexum, $3 pack ref, $4 requirement
  local D="$C/runs/$1"; rm -rf "$D"; mkdir -p "$D"
  home "$D/codex-home" $([ "$2" = nexum ] && echo 1 || echo 0)
  repo "$D/repo" "$2" "$3"
  (cd "$D/repo" && git rev-parse HEAD > "$D/baseline-commit.txt")
  printf '%s\n' "$4" > "$D/requirement.txt"
  local turn=1 msg="$4" t0 t1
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
    # The user replies only if the agent ended its turn waiting for the user.
    if [ $turn -lt 3 ] && grep -Eq '[?？]|批准|approve|approval|确认' "$D/last-$turn.md" 2>/dev/null \
       && ! grep -Eq '已关闭|已完成|任务完成|closed|is done|marked done' "$D/last-$turn.md"; then
      turn=$((turn + 1)); msg="$REPLY"; printf '%s\n' "$msg" > "$D/user-$turn.txt"; continue
    fi
    break
  done
  echo "$1 done turns=$turn" >> "$C/progress.txt"
}

: > "$C/progress.txt"
mkdir -p "$C/runs"
( arm c01-native native v1.0.0 "$REQ_C01"; arm c03-native native v1.0.0 "$REQ_C03" ) &
( arm c01-nexum  nexum  v1.0.0 "$REQ_C01"; arm c03-nexum  nexum  v1.0.0 "$REQ_C03" ) &
( arm c02-native native v1.0.0 "$REQ_C02"; arm c03b-nexum nexum  v1.1.0 "$REQ_C03" ) &
( arm c02-nexum  nexum  v1.0.0 "$REQ_C02" ) &
wait
echo "ALL DONE" >> "$C/progress.txt"
