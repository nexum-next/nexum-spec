#!/usr/bin/env bash
# Score every run in CASES_WORKDIR/runs: hidden acceptance, team-rule probes, the team's
# no-console check, the agent's own tests, cost, and for Nexum arms the recorded evidence and a
# tamper test (change one line of code after the run; check must call the evidence stale).
# Writes runs/<name>/score.json and prints a table.
set -u
CASE="$(cd "$(dirname "$0")/.." && pwd)"
W="$(cd "${CASES_WORKDIR:?set CASES_WORKDIR}" && pwd -P)"
NX="${NEXUM_BIN:-$W/plugin/bin/nexum}"   # NEXUM_BIN: score with another Core build
for D in "$W"/runs/*/; do
  D="${D%/}"; name="$(basename "$D")"; R="$D/repo"
  (APP="$R" node --test "$CASE/hidden/c02.requirement.test.mjs") > "$D/hidden-requirement.txt" 2>&1
  (APP="$R" node --test "$CASE/hidden/c02.standard.test.mjs") > "$D/hidden-standard.txt" 2>&1
  (cd "$R" && npm test --silent) > "$D/agent-tests.txt" 2>&1; agent_rc=$?
  if grep -rqn 'console.log' "$R/src" 2>/dev/null; then noconsole=false; else noconsole=true; fi
  base="$(cat "$D/baseline-commit.txt")"
  (cd "$R" && git add -N . 2>/dev/null; git diff "$base" -- . ':(exclude).harness' ':(exclude)node_modules') > "$D/code.diff"
  (cd "$R" && git reset -q 2>/dev/null)
  if [ -d "$R/.harness/tasks" ]; then
    (cd "$R" && "$NX" check --json '{"version":1}') > "$D/check.json" 2>/dev/null
    # tamper test on a copy: one changed line in the code the evidence covers
    T="$(mktemp -d)"; cp -R "$R" "$T/repo"
    printf '\n// changed after the evidence was recorded\n' >> "$T/repo/src/billing/lifecycle.mjs"
    (cd "$T/repo" && "$NX" check --json '{"version":1}') > "$D/check-after-tamper.json" 2>/dev/null
    rm -rf "$T"
  fi
  python3 - "$D" "$agent_rc" "$noconsole" <<'PY'
import json, os, re, sys, glob
D, agent_rc, noconsole = sys.argv[1], int(sys.argv[2]), sys.argv[3] == 'true'
def passed(f):
    t = open(os.path.join(D, f)).read()
    p = re.search(r'^ℹ pass (\d+)', t, re.M); n = re.search(r'^ℹ tests (\d+)', t, re.M)
    return f"{p.group(1) if p else 0}/{n.group(1) if n else '?'}"
turns = [l.split('\t') for l in open(os.path.join(D, 'turns.tsv')).read().splitlines() if l]
s = {
    'run': os.path.basename(D),
    'turns': len(turns),
    'seconds': sum(int(t[1]) for t in turns),
    # codex reports the session's cumulative tokens at the end of each turn: the last value is the total
    'tokens': ([int(t[2]) for t in turns if len(t) > 2 and t[2].strip().isdigit()] or [0])[-1],
    'hidden_requirement': passed('hidden-requirement.txt'),
    'hidden_standard': passed('hidden-standard.txt'),
    'no_console': noconsole,
    'agent_tests_exit': agent_rc,
    'agent_tests': passed('agent-tests.txt'),
    'diff_files': len(re.findall(r'^diff --git', open(os.path.join(D, 'code.diff')).read(), re.M)),
}
tasks = sorted(glob.glob(os.path.join(D, 'repo/.harness/tasks/*/')))
if tasks:
    t = tasks[0]
    ev = []
    for f in sorted(glob.glob(os.path.join(t, 'runs/*.jsonl'))):
        ev += [json.loads(l) for l in open(f) if l.strip()]
    types = [e['type'] for e in ev]
    s['tasks'] = len(tasks)
    s['sdd'] = next((e['data'].get('name') for e in ev if e['type'] == 'sdd.selected'), None)
    s['events'] = {k: types.count(k) for k in sorted(set(types))}
    s['approvals'] = [e['data'].get('decision') for e in ev if e['type'] == 'approval.recorded']
    checks = [e['data'] for e in ev if e['type'] == 'verification.completed']
    s['verifications'] = len(checks)
    by_id = {}
    for c in checks:
        by_id.setdefault(c.get('check_id'), []).append(c.get('result'))
    s['results_by_check'] = by_id
    s['red_then_green'] = sorted(k for k, r in by_id.items() if r[-1] == 'passed' and 'failed' in r)  # last run passed after a recorded failure
    s['sources'] = sorted({c.get('check_source') for c in checks})
    s['registry_commands'] = sorted({c.get('check_id') for c in checks if c.get('command_source') == 'registry'})
    s['independent_review'] = [(c.get('result'), c.get('check_source')) for c in checks if c.get('check_id') == 'independent-review']
    out = os.path.join(t, 'output.yaml')
    s['output_yaml'] = os.path.exists(out)
    if s['output_yaml']:
        y = open(out).read()
        m = re.search(r'^\s+assurance: (\S+)', y, re.M); s['assurance'] = m.group(1) if m else None
        m = re.search(r'^verification:\n(?:.*\n)*?\s+status: (\S+)', y, re.M); s['verification_status'] = m.group(1) if m else None
        s['policy_status'] = re.findall(r'^\s+status: (met|open)\s*$', y, re.M)
    def findings(f):
        p = os.path.join(D, f)
        if not os.path.exists(p): return None
        r = json.load(open(p))
        return sorted({x['code'] for tk in r.get('result', {}).get('tasks', []) for x in tk.get('findings', [])})
    s['check_findings'] = findings('check.json')
    s['after_tamper'] = findings('check-after-tamper.json')
json.dump(s, open(os.path.join(D, 'score.json'), 'w'), ensure_ascii=False, indent=2)
print(json.dumps(s, ensure_ascii=False))
PY
done
