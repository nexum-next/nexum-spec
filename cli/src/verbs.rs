// Agent-facing verbs: `nexum task start | decide | verify | done | resume`. Short arguments in, a
// few lines of text out. They call the same commands as the JSON protocol (the data format does
// not change), and Core observes the facts itself: which artifacts changed, which checks the
// Policy requires, the delivery state. `--json` prints the protocol envelope instead of text.

use crate::assets;
use crate::cmds;
use crate::error::{Error, Result};
use crate::proto::{self, Request};
use crate::repo;
use crate::store;
use crate::util::{cwd, exists, find_repo_root, join, read_bytes, read_dir, read_text, relative, resolve, sha256};
use crate::value::{Obj, Value};

const USAGE: &str = "nexum task start \"<title>\" --paths <file>... [--sdd <name>] [--by user|agent] [--reason <text>]
nexum task decide approved|changes_requested|rejected --by <name> [--note <text>] [--artifact <file>...]
nexum task verify [--expect fail] | --id <check> [--cmd <command> | --agent-result passed|failed --note <text> | --manual-result passed|failed --by <name>]
nexum task done [--status finished|failed|abandoned] [--artifact <file>...]
nexum task resume [--task <id>]
Common: --task <id> (default: the open task in this repository), --json (protocol envelope)";

/// Third-party methods a Policy may name; must match THIRD_PARTY_SDDS in cmds.rs.
const SUPERPOWERS_ENTRY: &str = "superpowers:brainstorming";
const NATIVE_ENTRY: &str = "host:native";

struct Args {
    pos: Vec<String>,
    flags: Vec<(String, Vec<String>)>,
}

impl Args {
    fn parse(args: &[String]) -> Result<Args> {
        const MULTI: &[&str] = &["paths", "artifact"];
        const BOOL: &[&str] = &["json"];
        const ONE: &[&str] =
            &["sdd", "by", "reason", "note", "task", "id", "cmd", "agent-result", "manual-result", "expect", "status", "sdd-version", "timeout"];
        let mut pos = Vec::new();
        let mut flags: Vec<(String, Vec<String>)> = Vec::new();
        let mut i = 0;
        while i < args.len() {
            let a = &args[i];
            if let Some(name) = a.strip_prefix("--") {
                let name = name.to_string();
                let mut vals = Vec::new();
                if MULTI.contains(&name.as_str()) {
                    while i + 1 < args.len() && !args[i + 1].starts_with("--") {
                        i += 1;
                        vals.extend(args[i].split(',').filter(|s| !s.trim().is_empty()).map(|s| s.trim().to_string()));
                    }
                } else if ONE.contains(&name.as_str()) {
                    i += 1;
                    let v = args.get(i).ok_or_else(|| Error::Usage(format!("--{name} needs a value\n{USAGE}")))?;
                    vals.push(v.clone());
                } else if !BOOL.contains(&name.as_str()) {
                    return Err(Error::Usage(format!("unknown option --{name}\n{USAGE}")));
                }
                flags.push((name, vals));
            } else {
                pos.push(a.clone());
            }
            i += 1;
        }
        Ok(Args { pos, flags })
    }
    fn one(&self, k: &str) -> Option<String> {
        self.flags.iter().rev().find(|(n, _)| n == k).and_then(|(_, v)| v.first().cloned())
    }
    fn many(&self, k: &str) -> Vec<String> {
        self.flags.iter().filter(|(n, _)| n == k).flat_map(|(_, v)| v.clone()).collect()
    }
    fn has(&self, k: &str) -> bool {
        self.flags.iter().any(|(n, _)| n == k)
    }
}

/// Result of a verb: the lines shown to the agent and the combined data for `--json`.
struct Said {
    lines: Vec<String>,
    data: Obj,
    warnings: Vec<String>,
}

impl Said {
    fn new() -> Said {
        Said { lines: Vec::new(), data: Obj::new(), warnings: Vec::new() }
    }
    fn say(&mut self, s: impl Into<String>) {
        self.lines.push(s.into());
    }
}

pub fn run(args: &[String]) -> (String, i32) {
    let verb = args.first().cloned().unwrap_or_default();
    let label = format!("task {verb}");
    let parsed = match Args::parse(args.get(1..).unwrap_or(&[])) {
        Ok(a) => a,
        Err(e) => return (format!("error: {}\n", e.message()), e.exit_code()),
    };
    let json = parsed.has("json");
    let result = match verb.as_str() {
        "start" => start(&parsed),
        "decide" => decide(&parsed),
        "verify" => verify(&parsed),
        "done" => done(&parsed),
        "resume" => resume(&parsed),
        "" | "help" | "--help" | "-h" => return (format!("{USAGE}\n"), 0),
        other => Err(Error::Usage(format!("unknown verb {other:?}\n{USAGE}"))),
    };
    match result {
        Ok(s) if json => (proto::ok_response(&label, Value::Obj(s.data), &s.warnings), 0),
        Ok(s) => {
            let mut text = s.lines.join("\n");
            for w in &s.warnings {
                text.push_str(&format!("\nnote: {w}"));
            }
            text.push('\n');
            (text, 0)
        }
        Err(e) if json => (proto::error_response(&label, &e, &[]), e.exit_code()),
        Err(e) => (format!("error: {}\n", e.message()), e.exit_code()),
    }
}

fn home() -> Result<String> {
    let c = cwd();
    find_repo_root(&c)?.ok_or_else(|| Error::Usage(format!("{c} is not inside a git repository")))
}

fn req(home: &str, o: Obj) -> Request {
    Request { v: Value::Obj(o.with("version", 1i64).with("cwd", home)) }
}

/// The task the verb works on: `--task`, else the most recent task with an open Run.
fn current_task(home: &str, a: &Args) -> Result<String> {
    if let Some(t) = a.one("task") {
        return Ok(t);
    }
    let mut open = Vec::new();
    for t in store::list_tasks(home)? {
        if matches!(t.format, store::Format::Nexum(1)) {
            if let Ok(task) = store::open_task(home, &t.id) {
                if task.runs().last().is_some_and(|r| r.finished.is_none()) {
                    open.push(t.id.clone());
                }
            }
        }
    }
    open.sort();
    open.pop().ok_or_else(|| {
        Error::Usage("no open Nexum task in this repository: start one with `nexum task start`, or continue one with `nexum task resume --task <id>`".into())
    })
}

fn home_repo(task: &store::Task) -> (String, Option<String>, Option<String>) {
    let id = task.input.get("home_repo").js_string();
    let r = task.input.get("repositories").as_arr().and_then(|a| a.iter().find(|r| r.get("id").is_str(&id)).cloned()).unwrap_or(Value::Null);
    (id, r.get("remote").as_str().map(String::from), r.get("base_commit").as_str().map(String::from))
}

fn heading(path: &str) -> String {
    read_text(path)
        .ok()
        .and_then(|t| t.lines().find(|l| l.starts_with("# ")).map(|l| l[2..].trim().to_string()))
        .unwrap_or_else(|| path.rsplit('/').next().unwrap_or(path).to_string())
}

/// Register the task's artifacts that are new or changed: everything in its artifacts directory,
/// Superpowers' design docs and plans changed in this task, and `--artifact` files.
fn capture_artifacts(home: &str, task_id: &str, extra: &[String]) -> Result<Vec<String>> {
    let task = store::open_task(home, task_id)?;
    let (rid, _, base) = home_repo(&task);
    let output = cmds::build_output(&task)?;
    let known: Vec<(String, String)> = output
        .get("artifacts")
        .as_arr()
        .map(|a| a.iter().filter(|x| x.get("repo_id").is_str(&rid)).map(|x| (x.get("path").js_string(), x.get("digest").js_string())).collect())
        .unwrap_or_default();
    let mut candidates: Vec<String> = Vec::new();
    let art_dir = join(&[&task.dir, "artifacts"]);
    if let Ok(entries) = read_dir(&art_dir) {
        for e in entries.into_iter().filter(|e| !e.is_dir) {
            candidates.push(relative(home, &join(&[&art_dir, &e.name])));
        }
    }
    for f in repo::changed_files(home, base.as_deref())? {
        if (f.starts_with("docs/superpowers/specs/") || f.starts_with("docs/superpowers/plans/")) && f.ends_with(".md") {
            candidates.push(f);
        }
    }
    for x in extra {
        let abs = resolve(&[&cwd(), x]);
        if !exists(&abs) {
            return Err(Error::NotFound(format!("artifact {x} does not exist")));
        }
        candidates.push(relative(home, &abs));
    }
    let mut items = Vec::new();
    let mut paths = Vec::new();
    for rel in candidates {
        if paths.contains(&rel) {
            continue;
        }
        let abs = join(&[home, &rel]);
        let digest = sha256(&read_bytes(&abs)?);
        if known.iter().any(|(p, d)| *p == rel && *d == digest) {
            continue;
        }
        items.push(Value::Obj(Obj::new().with("repo_id", rid.as_str()).with("path", rel.as_str()).with("title", heading(&abs))));
        paths.push(rel);
    }
    if !items.is_empty() {
        cmds::register(&req(home, Obj::new().with("task_id", task_id).with("artifacts", Value::Arr(items))))?;
    }
    Ok(paths)
}

/// Superpowers' version from the host's plugin cache (Claude Code when CLAUDECODE is set, else
/// Codex), or None.
fn superpowers_version() -> Option<String> {
    let h = std::env::var("HOME").unwrap_or_default();
    let caches: Vec<(String, &str)> = if std::env::var("CLAUDECODE").is_ok() {
        vec![(format!("{h}/.claude/plugins/cache"), ".claude-plugin/plugin.json")]
    } else {
        let codex = std::env::var("CODEX_HOME").unwrap_or_else(|_| format!("{h}/.codex"));
        vec![(format!("{codex}/plugins/cache"), ".codex-plugin/plugin.json")]
    };
    let mut found: Vec<String> = Vec::new();
    for (cache, manifest) in caches {
        for market in read_dir(&cache).unwrap_or_default().into_iter().filter(|e| e.is_dir) {
            let sp = join(&[&cache, &market.name, "superpowers"]);
            for v in read_dir(&sp).unwrap_or_default().into_iter().filter(|e| e.is_dir) {
                let m = join(&[&sp, &v.name, manifest]);
                if let Ok(t) = read_text(&m) {
                    if let Ok(j) = crate::value::parse_json(&t) {
                        if let Some(ver) = j.get("version").as_str() {
                            found.push(ver.to_string());
                        }
                    }
                }
            }
        }
    }
    found.sort();
    found.pop()
}

fn sdd_request(name: &str, candidates: &[Value], by: &str, reason: &str, version: Option<String>) -> Result<Value> {
    if let Some(c) = candidates.iter().find(|c| c.get("name").is_str(name)) {
        return Ok(Value::Obj(
            Obj::new().with("source", c.get("source").js_string()).with("name", name).with("selected_by", by).with("reason", reason),
        ));
    }
    if name == "native" {
        let mut o = Obj::new().with("source", "third_party").with("name", "native").with("entry", NATIVE_ENTRY).with("selected_by", by).with("reason", reason);
        if let Some(v) = version {
            o.set("version", Value::from(v));
        }
        return Ok(Value::Obj(o));
    }
    if name == "superpowers" {
        let mut o = Obj::new().with("source", "third_party").with("name", name).with("entry", SUPERPOWERS_ENTRY).with("selected_by", by).with("reason", reason);
        if let Some(v) = version.or_else(superpowers_version) {
            o.set("version", Value::from(v));
        }
        return Ok(Value::Obj(o));
    }
    let names: Vec<String> = candidates.iter().map(|c| c.get("name").js_string()).collect();
    let avail = if names.is_empty() { "native, superpowers".to_string() } else { format!("native, superpowers, {}", names.join(", ")) };
    Err(Error::Usage(format!("unknown SDD {name:?}: available {avail}")))
}

fn start(a: &Args) -> Result<Said> {
    let title = a.pos.join(" ");
    if title.trim().is_empty() {
        return Err(Error::Usage(format!("a title is required\n{USAGE}")));
    }
    let home = home()?;
    let paths = a.many("paths");
    let planned: Vec<Value> = paths.iter().map(|p| Value::Obj(Obj::new().with("path", relative(&home, &resolve(&[&cwd(), p]))))).collect();
    let d = cmds::discover(&req(&home, Obj::new().with("planned_paths", Value::Arr(planned.clone()))))?;
    let mut s = Said::new();
    s.warnings.extend(d.warnings);
    if let Some(err) = d.result.get("engineering").get("error").as_str() {
        return Err(Error::Other(format!("cannot load team engineering assets: {err}")));
    }
    let candidates = d.result.get("sdd").as_arr().cloned().unwrap_or_default();
    let suggestion = d.result.get("sdd_suggestion").clone();
    let by = a.one("by").unwrap_or_else(|| "agent".into());
    let (name, reason) = match a.one("sdd") {
        Some(n) => (n, a.one("reason").unwrap_or_else(|| "chosen for this change".into())),
        None if !suggestion.is_nullish() => {
            let rules = suggestion.get("rules").as_arr().map(|r| r.iter().map(|x| x.js_string()).collect::<Vec<_>>().join(", ")).unwrap_or_default();
            let Some(n) = suggestion.get("name").as_str().map(String::from) else {
                return Err(Error::Confirm(
                    format!("the matched Policy rules ({rules}) accept no common SDD: ask the user, then pass --sdd <name> --by user"),
                    suggestion.clone(),
                ));
            };
            if suggestion.get("source").is_str("third_party") && n != "native" {
                let installed = n == "superpowers" && superpowers_version().is_some();
                if !installed {
                    return Err(Error::Confirm(
                        format!(
                            "Policy {rules} expects {n}, which runs from the host's own installation and was not found in the host plugin cache. If the host lists the skill {}, run this again with --sdd {n}. Otherwise tell the user it is required and how to install it ({}); if they decline, use --sdd native --by user --reason \"<why>\".",
                            suggestion.get("entry").js_string(),
                            suggestion.get("install").js_string()
                        ),
                        suggestion.clone(),
                    ));
                }
            }
            (n, a.one("reason").unwrap_or_else(|| format!("Policy {rules} expects it")))
        }
        None => ("native".to_string(), a.one("reason").unwrap_or_else(|| "default native workflow (Lite SDD)".into())),
    };
    let sdd = sdd_request(&name, &candidates, &by, &reason, a.one("sdd-version"))?;
    let p = cmds::prepare(&req(
        &home,
        Obj::new().with("requirement", Value::Obj(Obj::new().with("title", title.as_str()))).with("sdd", sdd).with("planned_paths", Value::Arr(planned)),
    ))?;
    s.warnings.extend(p.warnings);
    let r = &p.result;
    let assets_v = r.get("assets");
    let sdd_v = assets_v.get("sdd");
    s.say(format!("Nexum task {} started: {title}", r.get("task_id").js_string()));
    let entry = if sdd_v.get("entry_path").is_nullish() { format!("host skill {}", sdd_v.get("host_entry").js_string()) } else { sdd_v.get("entry_path").js_string() };
    s.say(format!("SDD: {name} ({by}: {reason}). Follow it: {entry}"));
    let hints = assets_v.get("policy_hints").as_arr().cloned().unwrap_or_default();
    let mut required: Vec<String> = Vec::new();
    for h in &hints {
        s.say(format!("Policy: {}", h.get("message").js_string()));
        for c in h.get("require").get("checks").as_arr().cloned().unwrap_or_default() {
            if !required.contains(&c.js_string()) {
                required.push(c.js_string());
            }
        }
    }
    let mut reads = Vec::new();
    for k in ["baseline", "policy_md"] {
        if let Some(x) = assets_v.get(k).as_str() {
            reads.push(x.to_string());
        }
    }
    s.say(format!("Read: {}", reads.join(", ")));
    let rules: Vec<String> = assets_v.get("rules").as_arr().map(|a| a.iter().map(|x| x.get("path").js_string()).filter(|p| !p.ends_with("/baseline.md")).collect()).unwrap_or_default();
    if !rules.is_empty() {
        s.say(format!(
            "Team rules: read the ones that apply to this change; the spec needs a \"Team rules\" section mapping each to the AC that proves it or why it does not apply: {}",
            rules.join(", ")
        ));
    }
    let skills: Vec<String> = assets_v
        .get("skills")
        .as_arr()
        .map(|a| a.iter().map(|x| x.get("path").js_string()).filter(|p| !p.is_empty()).collect())
        .unwrap_or_default();
    if !skills.is_empty() {
        s.say(format!("Team skills: read the ones that apply to this change: {}", skills.join(", ")));
    }
    if !required.is_empty() {
        let policy = match assets_v.get("root").as_str() {
            Some(t) => assets::read_policy(t).unwrap_or(Value::Null),
            None => Value::Null,
        };
        let repo_id = r.get("home_repo").as_str().map(String::from).unwrap_or_default();
        let (registered, own): (Vec<String>, Vec<String>) =
            required.iter().cloned().partition(|id| matches!(assets::registered_check(&policy, id, &repo_id, None), Ok(Some(_))));
        let mut line = String::from("Checks the Policy requires:");
        if !registered.is_empty() {
            line.push_str(&format!(" {} (registered; `nexum task verify` runs them)", registered.join(", ")));
        }
        if !own.is_empty() {
            line.push_str(&format!(" {} (record your result: `nexum task verify --id <check> --agent-result passed|failed --note \"...\"`)", own.join(", ")));
        }
        s.say(line);
    }
    s.say("Next: write the spec/design doc and ask the user to confirm (do not call register or check manually); after they decide, `nexum task decide approved --by <name>` (local record; Harness enforces Hub sign-off); for the red test run `nexum task verify --expect fail --id <check>`; at the end `nexum task done`.");
    s.data = Obj::new().with("discover", d.result).with("prepare", p.result);
    Ok(s)
}

fn decide(a: &Args) -> Result<Said> {
    let decision = a.pos.first().cloned().unwrap_or_default();
    if !["approved", "changes_requested", "rejected"].contains(&decision.as_str()) {
        return Err(Error::Usage(format!("decide needs approved, changes_requested or rejected\n{USAGE}")));
    }
    let by = a.one("by").ok_or_else(|| Error::Usage("--by <name of the person who decided> is required".into()))?;
    let home = home()?;
    let id = current_task(&home, a)?;
    let captured = capture_artifacts(&home, &id, &a.many("artifact"))?;
    let mut data = Obj::new().with("decision", decision.as_str()).with("by", by.as_str());
    if let Some(n) = a.one("note") {
        data.set("note", Value::from(n));
    }
    let r = cmds::record(&req(&home, Obj::new().with("task_id", id.as_str()).with("type", "approval.recorded").with("data", Value::Obj(data))))?;
    let mut s = Said::new();
    s.warnings.extend(r.warnings);
    let bound: Vec<String> = r.result.get("event").get("data").get("artifacts").as_arr().map(|x| x.iter().map(|v| v.get("path").js_string()).collect()).unwrap_or_default();
    s.say(format!("Recorded: {decision} by {by} (a record, not a sign-off; Harness decides on formal approvals)."));
    if !captured.is_empty() {
        s.say(format!("Registered: {}", captured.join(", ")));
    }
    if !bound.is_empty() {
        s.say(format!("Bound to: {}", bound.join(", ")));
    }
    s.data = Obj::new().with("task_id", id.as_str()).with("registered", Value::from(captured)).with("record", r.result);
    Ok(s)
}

/// The checks the matched Policy rules require, split into registered ones (Core runs them) and
/// the rest (the agent or a person gives the result).
fn required_checks(task: &store::Task) -> Result<(Vec<String>, Vec<String>)> {
    let output = cmds::build_output(task)?;
    let (rid, remote, _) = home_repo(task);
    let mut ids: Vec<String> = Vec::new();
    for p in output.get("policy").as_arr().cloned().unwrap_or_default() {
        for c in p.get("checks").as_arr().cloned().unwrap_or_default() {
            let id = c.get("id").js_string();
            if !ids.contains(&id) {
                ids.push(id);
            }
        }
    }
    let policy = match assets::tree_for_record(&task.engineering(), &task.home)? {
        Some(t) => assets::read_policy(&t)?,
        None => Value::Null,
    };
    Ok(ids.into_iter().partition(|id| matches!(assets::registered_check(&policy, id, &rid, remote.as_deref()), Ok(Some(_)))))
}

fn run_checks(home: &str, id: &str, checks: Vec<Value>, s: &mut Said, expect_fail: bool) -> Result<Value> {
    let v = cmds::verify(&req(home, Obj::new().with("task_id", id).with("checks", Value::Arr(checks))))?;
    s.warnings.extend(v.warnings);
    let results = v.result.get("checks").as_arr().cloned().unwrap_or_default();
    let any_failed = results.iter().any(|c| c.get("result").is_str("failed"));
    for c in &results {
        let result = c.get("result").js_string();
        let how = match c.get("command").as_str() {
            Some(cmd) => format!("`{cmd}`"),
            None => format!("{} result", c.get("source").js_string()),
        };
        let mut line = format!("{}: {result} ({how})", c.get("id").js_string());
        if expect_fail {
            if result == "failed" {
                line.push_str(", as expected for the failing run before the change");
            } else if !any_failed {
                line.push_str(", although a failing run was expected: it does not show the test fails without the change");
            }
        }
        if result == "failed" {
            if let Some(t) = c.get("output_tail").as_str() {
                let tail: Vec<&str> = t.lines().rev().take(8).collect();
                line.push_str(&format!("\n  {}", tail.into_iter().rev().collect::<Vec<_>>().join("\n  ")));
            }
        }
        s.say(line);
    }
    Ok(v.result)
}

fn verify(a: &Args) -> Result<Said> {
    let home = home()?;
    let id = current_task(&home, a)?;
    let task = store::open_task(&home, &id)?;
    let (rid, _, _) = home_repo(&task);
    let expect_fail = match a.one("expect").as_deref() {
        None => false,
        Some("fail") => true,
        Some(x) => return Err(Error::Usage(format!("--expect takes fail, not {x}"))),
    };
    let mut s = Said::new();
    let checks: Vec<Value> = if let Some(cid) = a.one("id") {
        let mut o = Obj::new().with("id", cid.as_str()).with("repo_id", rid.as_str());
        if let Some(cmd) = a.one("cmd") {
            o.set("command", Value::from(cmd));
        } else if let Some(r) = a.one("agent-result") {
            o.set("agent", Value::Obj(Obj::new().with("result", r.as_str()).with("note", Value::from(a.one("note")))));
        } else if let Some(r) = a.one("manual-result") {
            let by = a.one("by").ok_or_else(|| Error::Usage("--manual-result needs --by <name>".into()))?;
            o.set("manual", Value::Obj(Obj::new().with("result", r.as_str()).with("by", by.as_str()).with("note", Value::from(a.one("note")))));
        }
        if let Some(t) = a.one("timeout").and_then(|t| t.parse::<i64>().ok()) {
            o.set("timeout_s", Value::from(t));
        }
        vec![Value::Obj(o)]
    } else {
        let (registered, own) = required_checks(&task)?;
        if registered.is_empty() {
            return Err(Error::Usage(format!(
                "no registered checks to run{}: run one with --id <name> --cmd \"<command>\"",
                if own.is_empty() { String::new() } else { format!(" ({} need a result from you or a person)", own.join(", ")) }
            )));
        }
        if !own.is_empty() {
            s.warnings.push(format!("{} have no registered command: record the result with --id <check> --agent-result or --manual-result", own.join(", ")));
        }
        registered.iter().map(|c| Value::Obj(Obj::new().with("id", c.as_str()).with("repo_id", rid.as_str()))).collect()
    };
    let result = run_checks(&home, &id, checks, &mut s, expect_fail)?;
    s.data = Obj::new().with("task_id", id.as_str()).with("verify", result);
    Ok(s)
}

fn done(a: &Args) -> Result<Said> {
    let home = home()?;
    let id = current_task(&home, a)?;
    let status = a.one("status").unwrap_or_else(|| "finished".into());
    let mut s = Said::new();
    let captured = capture_artifacts(&home, &id, &a.many("artifact"))?;
    if !captured.is_empty() {
        s.say(format!("Registered: {}", captured.join(", ")));
    }
    // required, registered checks that did not run on the code as it is now
    let task = store::open_task(&home, &id)?;
    let (rid, _, base) = home_repo(&task);
    let now = repo::content_tree(&home);
    let (registered, _) = required_checks(&task)?;
    let stale: Vec<Value> = registered
        .iter()
        .filter(|cid| {
            let ran_on = task
                .events
                .iter()
                .rev()
                .find(|e| e.get("type").is_str("verification.completed") && e.get("data").get("repo_id").is_str(&rid) && e.get("data").get("check_id").is_str(cid))
                .and_then(|e| e.get("data").get("candidate").get("tree").as_str().map(String::from));
            ran_on.is_none() || ran_on != now
        })
        .map(|c| Value::Obj(Obj::new().with("id", c.as_str()).with("repo_id", rid.as_str())))
        .collect();
    if !stale.is_empty() {
        s.say("Final checks on the current code:");
        run_checks(&home, &id, stale, &mut s, false)?;
    }
    // delivery state of the home repository
    if let Some(st) = repo::observe(&home)? {
        let delivery = if st.dirty {
            "uncommitted"
        } else if st.head.is_some() && st.head != base {
            "committed"
        } else {
            "unchanged"
        };
        let task = store::open_task(&home, &id)?;
        let last = task.events.iter().rev().find(|e| e.get("type").is_str("delivery.updated") && e.get("data").get("repo_id").is_str(&rid));
        let same = last.is_some_and(|e| e.get("data").get("status").is_str(delivery) && e.get("data").get("commit").as_str() == st.head.as_deref());
        if !same {
            let data = Obj::new()
                .with("repo_id", rid.as_str())
                .with("status", delivery)
                .with("commit", Value::from(if delivery == "committed" { st.head.clone() } else { None }))
                .with("branch", Value::from(st.branch.clone()));
            cmds::record(&req(&home, Obj::new().with("task_id", id.as_str()).with("type", "delivery.updated").with("data", Value::Obj(data))))?;
        }
        s.say(format!("Delivery: {delivery}{}", st.branch.as_deref().map(|b| format!(" on {b}")).unwrap_or_default()));
    }
    let f = cmds::finalize(&req(&home, Obj::new().with("task_id", id.as_str()).with("status", status.as_str())))?;
    s.warnings.extend(f.warnings);
    let out = f.result.get("output").clone();
    let checks = out.get("verification").get("checks").as_arr().cloned().unwrap_or_default();
    if !checks.is_empty() {
        let list: Vec<String> = checks
            .iter()
            .map(|c| {
                let stale = matches!(c.get("current"), Value::Bool(false));
                format!("{} {} ({}){}", c.get("id").js_string(), c.get("result").js_string(), c.get("source").js_string(), if stale { ", code changed since" } else { "" })
            })
            .collect();
        s.say(format!("Evidence: {}", list.join("; ")));
    }
    let open: Vec<String> = out.get("policy").as_arr().cloned().unwrap_or_default().iter().filter(|p| p.get("status").is_str("open")).map(|p| p.get("rule").js_string()).collect();
    if !open.is_empty() {
        s.say(format!("Open: Policy {} still has open items (see the policy section of output.yaml)", open.join(", ")));
    }
    let c = cmds::check(&req(&home, Obj::new().with("task_id", id.as_str())))?;
    let findings: Vec<String> = c
        .result
        .get("tasks")
        .as_arr()
        .and_then(|t| t.first().cloned())
        .map(|t| t.get("findings").as_arr().cloned().unwrap_or_default())
        .unwrap_or_default()
        .iter()
        .filter(|x| !x.get("level").is_str("info"))
        .map(|x| format!("{}: {}", x.get("code").js_string(), x.get("message").js_string()))
        .collect();
    for x in &findings {
        s.say(format!("Finding {x}"));
    }
    s.say(format!(
        "Task {id} {status}; output in {}. In your summary lead with what the tests cover, what is not verified and the risks; committing and PRs stay with the user.",
        relative(&home, &join(&[&store::task_dir(&home, &id), "output.yaml"]))
    ));
    s.data = Obj::new().with("task_id", id.as_str()).with("registered", Value::from(captured)).with("output", out).with("findings", Value::from(findings));
    Ok(s)
}

fn resume(a: &Args) -> Result<Said> {
    let home = home()?;
    let mut o = Obj::new();
    if let Some(t) = a.one("task") {
        o.set("task_id", Value::from(t));
    }
    let r = cmds::resume(&req(&home, o))?;
    let mut s = Said::new();
    s.warnings.extend(r.warnings);
    s.say(format!("Nexum task {} resumed (run {}).", r.result.get("task_id").js_string(), r.result.get("run_id").js_string()));
    s.data = Obj::new().with("resume", r.result);
    Ok(s)
}
