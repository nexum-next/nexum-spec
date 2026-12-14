//! Eval & Summary Engine (`nexum eval` and `nexum summary`):
//! Runs portable rule probes + registered/repo/ad-hoc checks, binds results to a scoped code tree
//! (honoring default + policy `tree_ignore`), updates `.harness/tasks/<id>/output.yaml`, runs
//! Fail-closed checks, and renders honest PR Delivery Evidence Markdown cards.

use crate::anchor;
use crate::assets;
use crate::cmds;
use crate::error::{Error, Result};
use crate::proto::{self, Request};
use crate::repo;
use crate::store;
use crate::util::{cwd, exists, find_repo_root, join, read_bytes, read_dir, read_text, relative, resolve, sha256};
use crate::value::{Obj, Value};

const EVAL_USAGE: &str = "nexum eval [--config <file>] [--state-dir <dir>] [--paths <file>...] [--task <id>] [--title <text>] [--sdd <name>] [--by user|agent] [--artifact <file>...] [--check <id>=<cmd>...] [--checkpoint] [--approved-by <name>] [--review passed|failed --note <text>] [--markdown] [--strict] [--json]";
const SUMMARY_USAGE: &str = "nexum summary [--config <file>] [--state-dir <dir>] [--task <id>] [--markdown] [--json]";

fn home() -> Result<String> {
    let c = cwd();
    find_repo_root(&c)?.ok_or_else(|| Error::Usage(format!("{c} is not inside a git repository")))
}

fn req(home: &str, o: Obj) -> Request {
    Request { v: Value::Obj(o.with("version", 1i64).with("cwd", home)) }
}

fn find_open_or_latest_task(home: &str, want_open: bool) -> Result<Option<String>> {
    let mut ids = Vec::new();
    for t in store::list_tasks(home)? {
        if matches!(t.format, store::Format::Nexum(1)) {
            if let Ok(task) = store::open_task(home, &t.id) {
                if !want_open || task.runs().last().is_some_and(|r| r.finished.is_none()) {
                    ids.push(t.id.clone());
                }
            }
        }
    }
    ids.sort();
    Ok(ids.pop())
}

fn heading(path: &str) -> String {
    read_text(path)
        .ok()
        .and_then(|t| t.lines().find(|l| l.starts_with("# ")).map(|l| l[2..].trim().to_string()))
        .unwrap_or_else(|| path.rsplit('/').next().unwrap_or(path).to_string())
}

fn capture_artifacts(home: &str, task_id: &str, extra: &[String]) -> Result<Vec<String>> {
    let task = store::open_task(home, task_id)?;
    let rid = task.input.get("home_repo").js_string();
    let base = task
        .input
        .get("repositories")
        .as_arr()
        .and_then(|a| a.iter().find(|r| r.get("id").is_str(&rid)))
        .and_then(|r| r.get("base_commit").as_str().map(String::from));
    let output = cmds::build_output(&task)?;
    let known: Vec<(String, String)> = output
        .get("artifacts")
        .as_arr()
        .map(|a| a.iter().filter(|x| x.get("repo_id").is_str(&rid)).map(|x| (x.get("path").js_string(), x.get("digest").js_string())).collect())
        .unwrap_or_default();
    let mut candidates: Vec<String> = Vec::new();
    if store::state_dir_override().is_none() {
        let art_dir = join(&[&task.dir, "artifacts"]);
        if let Ok(entries) = read_dir(&art_dir) {
            for e in entries.into_iter().filter(|e| !e.is_dir) {
                candidates.push(relative(home, &join(&[&art_dir, &e.name])));
            }
        }
    }
    // Only register `.harness/specs/*.md` files added or modified in THIS task (never historical specs).
    for f in repo::changed_under(home, base.as_deref(), ".harness/specs")? {
        if f.ends_with(".md") {
            candidates.push(f);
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
        if !exists(&abs) {
            continue;
        }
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

fn check_coverage_counts(task: &store::Task, output: &Value) -> (usize, usize, usize) {
    let checks = output.get("verification").get("checks").as_arr().cloned().unwrap_or_default();
    let policy = assets::tree_for_record(&task.engineering(), &task.home)
        .ok()
        .flatten()
        .and_then(|t| assets::read_policy(&t).ok())
        .unwrap_or(Value::Null);
    let rid = task.input.get("home_repo").js_string();
    let remote = task
        .input
        .get("repositories")
        .as_arr()
        .and_then(|a| a.iter().find(|r| r.get("id").is_str(&rid)))
        .and_then(|r| r.get("remote").as_str().map(String::from));

    let mut probe_count = 0usize;
    let mut project_check_count = 0usize;
    let mut agent_count = 0usize;
    for c in &checks {
        let cid = c.get("id").js_string();
        let src = c.get("source").js_string();
        if src == "agent" {
            agent_count += 1;
        } else if assets::registered_probe(&policy, &cid, &rid, remote.as_deref()).is_some() {
            probe_count += 1;
        } else {
            project_check_count += 1;
        }
    }
    (project_check_count, probe_count, agent_count)
}

pub fn render_markdown_summary(task: &store::Task, output: &Value, findings: &[Value]) -> String {
    let eng = output.get("engineering");
    let eng_str = match eng.get("source").as_str() {
        Some("config") => {
            let c = eng.get("commit").js_string();
            let short = &c[..8.min(c.len())];
            let rf = eng.get("ref").as_str().map(|r| format!(" (`{r}`)")).unwrap_or_default();
            format!("`{}@{short}`{rf}", eng.get("repository").js_string())
        }
        _ => format!("`builtin@{}`", eng.get("version").js_string()),
    };
    let policies = output.get("policy").as_arr().cloned().unwrap_or_default();
    let checks = output.get("verification").get("checks").as_arr().cloned().unwrap_or_default();
    let (project_checks, probe_checks, agent_checks) = check_coverage_counts(task, output);
    let warnings: Vec<&Value> = findings.iter().filter(|f| !f.get("level").is_str("info")).collect();
    let all_met = warnings.is_empty() && policies.iter().all(|p| p.get("status").is_str("met"));
    let pol_names: Vec<String> = policies.iter().map(|p| p.get("rule").js_string()).collect();
    let probes_only = project_checks == 0 && probe_checks > 0;

    let headline = if pol_names.is_empty() {
        let badge = if !warnings.is_empty() {
            "⚠️ OPEN ITEMS"
        } else if checks.is_empty() {
            "ℹ️ RECORDED (no checks configured)"
        } else if probes_only {
            "✅ PROBES ONLY (no repo tests recorded)"
        } else {
            "✅ VERIFIED"
        };
        format!("### Nexum Delivery Evidence — {badge}")
    } else {
        format!(
            "### Nexum Delivery Evidence — `policy: {}` {}",
            pol_names.join(", "),
            if all_met { "✅ MET" } else { "⚠️ OPEN" }
        )
    };
    let mut lines = vec![headline, String::new()];
    lines.push(format!("- **Task**: `{}` (`{}`)", task.id, output.get("execution_status").js_string()));
    lines.push(format!("- **Engineering Assets**: {eng_str}"));
    let sdd = output.get("sdd");
    lines.push(format!("- **SDD**: `{}` (`{}`)", sdd.get("name").js_string(), sdd.get("version").js_string()));
    lines.push(format!("- **Assurance**: `{}` (`{}`)", output.get("verification").get("assurance").js_string(), output.get("verification").get("status").js_string()));
    let cov_desc = if checks.is_empty() {
        "none (no checks or probes configured)".to_string()
    } else if probes_only {
        format!("static portable probes only ({probe_checks}); no project test check recorded")
    } else {
        let mut parts = Vec::new();
        if project_checks > 0 {
            parts.push(format!("{project_checks} project/policy check(s)"));
        }
        if probe_checks > 0 {
            parts.push(format!("{probe_checks} portable probe(s)"));
        }
        if agent_checks > 0 {
            parts.push(format!("{agent_checks} agent review(s)"));
        }
        parts.join(", ")
    };
    lines.push(format!("- **Coverage**: {cov_desc}"));

    let approvals = output.get("approvals").as_arr().cloned().unwrap_or_default();
    if let Some(ap) = approvals.iter().rev().find(|a| a.get("decision").is_str("approved") && a.get("state").is_str("current")) {
        lines.push(format!(
            "- **Conversation Approval**: `{}` (informational; Hub enforces formal sign-off)",
            ap.get("by").js_string()
        ));
    }

    if !checks.is_empty() {
        lines.push(String::new());
        lines.push("| Check | Source | Result | Freshness |".into());
        lines.push("|---|---|---|---|".into());
        for c in &checks {
            let res = c.get("result").js_string();
            let res_icon = if res == "passed" { "✅ passed" } else { "❌ failed" };
            let cur = match c.get("current") {
                Value::Bool(true) => "✅ current",
                Value::Bool(false) => "❌ stale",
                _ => "⚠️ unverified",
            };
            lines.push(format!("| `{}` | {} | {} | {} |", c.get("id").js_string(), c.get("source").js_string(), res_icon, cur));
        }
    }

    let waivers: Vec<&Value> = findings.iter().filter(|f| f.get("code").is_str("waiver.active")).collect();
    if !waivers.is_empty() {
        lines.push(String::new());
        lines.push("**Active waivers**:".into());
        for w in waivers {
            lines.push(format!("- {}", w.get("message").js_string()));
        }
    }

    if !warnings.is_empty() {
        lines.push(String::new());
        lines.push("**Findings**:".into());
        for w in warnings {
            lines.push(format!("- `{}`: {}", w.get("code").js_string(), w.get("message").js_string()));
        }
    } else if probes_only {
        lines.push(String::new());
        lines.push("> ℹ️ Only static portable probes ran; configure `.harness/config.yaml` `checks:` or pass `--check test=\"<cmd>\"` to record project test verification.".into());
    } else {
        lines.push(String::new());
        lines.push("> ℹ️ Any subsequent code change outside ignored doc paths will invalidate these checks until re-verified.".into());
    }
    format!("{}\n", lines.join("\n"))
}

struct EvalArgs {
    paths: Vec<String>,
    task: Option<String>,
    title: Option<String>,
    sdd: Option<String>,
    by: Option<String>,
    artifacts: Vec<String>,
    checks: Vec<(String, String)>,
    checkpoint: bool,
    approved_by: Option<String>,
    review: Option<String>,
    note: Option<String>,
    markdown: bool,
    strict: bool,
    json: bool,
    help: bool,
}

fn parse_check_spec(raw: &str) -> Result<(String, String)> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(Error::Usage("--check needs <id>=<command> or <command>".into()));
    }
    if let Some((id, cmd)) = trimmed.split_once('=') {
        let id = id.trim();
        let cmd = cmd.trim();
        if id.is_empty() || cmd.is_empty() {
            return Err(Error::Usage(format!("invalid --check {raw:?}: expected <id>=<command>")));
        }
        Ok((id.to_string(), cmd.to_string()))
    } else {
        Ok(("test".to_string(), trimmed.to_string()))
    }
}

fn parse_eval_args(args: &[String]) -> Result<EvalArgs> {
    let mut out = EvalArgs {
        paths: Vec::new(),
        task: None,
        title: None,
        sdd: None,
        by: None,
        artifacts: Vec::new(),
        checks: Vec::new(),
        checkpoint: false,
        approved_by: None,
        review: None,
        note: None,
        markdown: false,
        strict: false,
        json: false,
        help: false,
    };
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "-h" | "--help" | "help" => {
                out.help = true;
                return Ok(out);
            }
            "--markdown" => out.markdown = true,
            "--strict" => out.strict = true,
            "--checkpoint" => out.checkpoint = true,
            "--json" => out.json = true,
            "--paths" => {
                while i + 1 < args.len() && !args[i + 1].starts_with("--") {
                    i += 1;
                    out.paths.extend(args[i].split(',').map(|s| s.trim().to_string()).filter(|s| !s.is_empty()));
                }
            }
            "--artifact" => {
                while i + 1 < args.len() && !args[i + 1].starts_with("--") {
                    i += 1;
                    out.artifacts.extend(args[i].split(',').map(|s| s.trim().to_string()).filter(|s| !s.is_empty()));
                }
            }
            "--check" => {
                i += 1;
                let v = args.get(i).ok_or_else(|| Error::Usage("--check needs <id>=<command>".into()))?;
                out.checks.push(parse_check_spec(v)?);
            }
            "--task" => {
                i += 1;
                out.task = Some(args.get(i).ok_or_else(|| Error::Usage("--task needs a value".into()))?.clone());
            }
            "--title" => {
                i += 1;
                out.title = Some(args.get(i).ok_or_else(|| Error::Usage("--title needs a value".into()))?.clone());
            }
            "--sdd" => {
                i += 1;
                out.sdd = Some(args.get(i).ok_or_else(|| Error::Usage("--sdd needs a value".into()))?.clone());
            }
            "--by" => {
                i += 1;
                let v = args.get(i).ok_or_else(|| Error::Usage("--by needs user or agent".into()))?;
                if !["user", "agent"].contains(&v.as_str()) {
                    return Err(Error::Usage("--by must be user or agent".into()));
                }
                out.by = Some(v.clone());
            }
            "--approved-by" => {
                i += 1;
                out.approved_by = Some(args.get(i).ok_or_else(|| Error::Usage("--approved-by needs a name".into()))?.clone());
            }
            "--review" => {
                i += 1;
                let r = args.get(i).ok_or_else(|| Error::Usage("--review needs passed or failed".into()))?;
                if !["passed", "failed"].contains(&r.as_str()) {
                    return Err(Error::Usage("--review must be passed or failed".into()));
                }
                out.review = Some(r.clone());
            }
            "--note" => {
                i += 1;
                out.note = Some(args.get(i).ok_or_else(|| Error::Usage("--note needs a value".into()))?.clone());
            }
            other => return Err(Error::Usage(format!("unknown argument {other:?}\n{EVAL_USAGE}"))),
        }
        i += 1;
    }
    Ok(out)
}

pub fn run_eval(args: &[String]) -> (String, i32) {
    let parsed = match parse_eval_args(args) {
        Ok(a) => a,
        Err(e) => return (format!("error: {}\n", e.message()), e.exit_code()),
    };
    if parsed.help {
        return (format!("{EVAL_USAGE}\n"), 0);
    }
    let json = parsed.json;
    match execute_eval(&parsed) {
        Ok((text, data, strict_fail)) => {
            let code = if parsed.strict && strict_fail { 1 } else { 0 };
            if json {
                (proto::ok_response("eval", Value::Obj(data), &[]), code)
            } else {
                (text, code)
            }
        }
        Err(e) if json => (proto::error_response("eval", &e, &[]), e.exit_code()),
        Err(e) => (format!("error: {}\n", e.message()), e.exit_code()),
    }
}

fn normalize_sdd_alias(raw: &str) -> &str {
    match raw {
        "lite" => "native",
        "full" => "superpowers",
        other => other,
    }
}

fn build_sdd_value(
    requested: Option<&str>,
    anchor_sdd: Option<&str>,
    selected_by: &str,
    has_superpowers_artifacts: bool,
    candidates: &[Value],
) -> Result<Value> {
    let sp_ver = assets::detect_superpowers_version();
    if let Some(raw_name) = requested {
        let name = normalize_sdd_alias(raw_name);
        if name == "native" {
            return Ok(Value::Obj(
                Obj::new()
                    .with("source", "third_party")
                    .with("name", "native")
                    .with("entry", "host:native")
                    .with("selected_by", selected_by)
                    .with("reason", if selected_by == "user" { "user selected Lite SDD (native)" } else { "native agent workflow (Lite SDD)" }),
            ));
        }
        if name == "superpowers" {
            let mut o = Obj::new()
                .with("source", "third_party")
                .with("name", "superpowers")
                .with("entry", "superpowers:brainstorming")
                .with("selected_by", selected_by)
                .with("reason", if selected_by == "user" { "user selected Full SDD (superpowers)" } else { "superpowers workflow (Full SDD)" });
            if let Some(v) = sp_ver {
                o.set("version", Value::from(v));
            }
            return Ok(Value::Obj(o));
        }
        if let Some(c) = candidates.iter().find(|c| c.get("name").is_str(name)) {
            return Ok(Value::Obj(
                Obj::new()
                    .with("source", c.get("source").js_string())
                    .with("name", c.get("name").js_string())
                    .with("selected_by", selected_by)
                    .with("reason", "explicitly selected via nexum eval --sdd"),
            ));
        }
        return Err(Error::Usage(format!("unknown SDD {raw_name:?}: expected native (lite), superpowers (full), or a team SDD")));
    }

    // Inherit explicit user selection from `nexum context --mode lite|full` anchor.
    if let Some(raw_anchor) = anchor_sdd {
        let name = normalize_sdd_alias(raw_anchor);
        if name == "native" {
            return Ok(Value::Obj(
                Obj::new()
                    .with("source", "third_party")
                    .with("name", "native")
                    .with("entry", "host:native")
                    .with("selected_by", selected_by)
                    .with("reason", "user selected Lite SDD via nexum context --mode lite"),
            ));
        }
        if name == "superpowers" {
            if let Some(v) = sp_ver {
                return Ok(Value::Obj(
                    Obj::new()
                        .with("source", "third_party")
                        .with("name", "superpowers")
                        .with("entry", "superpowers:brainstorming")
                        .with("version", v)
                        .with("selected_by", selected_by)
                        .with("reason", "user selected Full SDD via nexum context --mode full"),
                ));
            }
            return Ok(Value::Obj(
                Obj::new()
                    .with("source", "third_party")
                    .with("name", "native")
                    .with("entry", "host:native")
                    .with("selected_by", selected_by)
                    .with("reason", "requested Full SDD but superpowers plugin is not installed in host"),
            ));
        }
        if let Some(c) = candidates.iter().find(|c| c.get("name").is_str(name)) {
            return Ok(Value::Obj(
                Obj::new()
                    .with("source", c.get("source").js_string())
                    .with("name", c.get("name").js_string())
                    .with("selected_by", selected_by)
                    .with("reason", "selected via nexum context --sdd"),
            ));
        }
    }

    // Objective detection: only auto-detect `superpowers` when Superpowers artifacts actually
    // changed in this task's diff AND the host has Superpowers installed (prevents false
    // `superpowers` records when an agent without the plugin manually writes docs/superpowers/).
    // Callers can always override explicitly with `--sdd superpowers`.
    if has_superpowers_artifacts {
        if let Some(v) = sp_ver {
            return Ok(Value::Obj(
                Obj::new()
                    .with("source", "third_party")
                    .with("name", "superpowers")
                    .with("entry", "superpowers:brainstorming")
                    .with("version", v)
                    .with("selected_by", selected_by)
                    .with("reason", "detected Superpowers artifacts and host plugin"),
            ));
        }
    }

    Ok(Value::Obj(
        Obj::new()
            .with("source", "third_party")
            .with("name", "native")
            .with("entry", "host:native")
            .with("selected_by", selected_by)
            .with("reason", "native agent workflow (Lite SDD)"),
    ))
}

fn execute_eval(a: &EvalArgs) -> Result<(String, Obj, bool)> {
    let home = home()?;
    let state = repo::observe(&home)?.ok_or_else(|| Error::Usage(format!("{home} is not inside a git repository")))?;
    let active_anchor = anchor::load(&home);
    let anchor_base = active_anchor.as_ref().and_then(|an| an.base_commit.clone());

    let mut target_paths: Vec<String> = a.paths.iter().map(|p| relative(&home, &resolve(&[&cwd(), p]))).collect();
    if let Some(an) = &active_anchor {
        for p in &an.planned_paths {
            if !target_paths.contains(p) {
                target_paths.push(p.clone());
            }
        }
    }
    let live_changed = repo::changed_files(&home, anchor_base.as_deref())?;
    for f in &live_changed {
        if !target_paths.contains(f) {
            target_paths.push(f.clone());
        }
    }

    // Reuse an open task, an anchor-bound task, or the latest task on the same base commit
    // (so re-running `nexum eval` after fixing a check or after `--checkpoint` keeps one task).
    let reusable = match find_open_or_latest_task(&home, true)? {
        Some(tid) => Some((tid, false)),
        None => {
            let anchor_task = active_anchor
                .as_ref()
                .and_then(|an| an.task_id.as_ref())
                .and_then(|tid| store::open_task(&home, tid).ok().map(|t| (tid.clone(), t)));
            if let Some((tid, t)) = anchor_task {
                let is_open = t.runs().last().is_some_and(|r| r.finished.is_none());
                Some((tid, !is_open))
            } else {
                match find_open_or_latest_task(&home, false)? {
                    Some(tid) => {
                        let t = store::open_task(&home, &tid)?;
                        let rid = t.input.get("home_repo").js_string();
                        let base = t
                            .input
                            .get("repositories")
                            .as_arr()
                            .and_then(|arr| arr.iter().find(|r| r.get("id").is_str(&rid)))
                            .and_then(|r| r.get("base_commit").as_str().map(String::from));
                        let expected_base = anchor_base.as_ref().or(state.head.as_ref());
                        if base.as_ref() == expected_base && expected_base.is_some() {
                            Some((tid, true))
                        } else {
                            None
                        }
                    }
                    None => None,
                }
            }
        }
    };

    let id = match (&a.task, reusable) {
        (Some(tid), _) => {
            let t = store::open_task(&home, tid)?;
            if t.runs().last().is_none_or(|r| r.finished.is_some()) {
                cmds::resume(&req(&home, Obj::new().with("task_id", tid.as_str())))?;
            }
            tid.clone()
        }
        (None, Some((tid, needs_resume))) => {
            if needs_resume {
                cmds::resume(&req(&home, Obj::new().with("task_id", tid.as_str())))?;
            }
            tid
        }
        (None, None) => {
            let planned: Vec<Value> = target_paths.iter().map(|p| Value::Obj(Obj::new().with("path", p.as_str()))).collect();
            let d = cmds::discover(&req(&home, Obj::new().with("planned_paths", Value::Arr(planned.clone()))))?;
            if let Some(err) = d.result.get("engineering").get("error").as_str() {
                return Err(Error::Other(format!("cannot load team engineering assets: {err}")));
            }
            let candidates = d.result.get("sdd").as_arr().cloned().unwrap_or_default();
            let has_sp_artifacts = live_changed
                .iter()
                .any(|f| (f.starts_with("docs/superpowers/specs/") || f.starts_with("docs/superpowers/plans/")) && f.ends_with(".md"));
            let anchor_sdd = active_anchor.as_ref().and_then(|an| an.requested_sdd.as_deref());
            let selected_by = a
                .by
                .as_deref()
                .or_else(|| active_anchor.as_ref().and_then(|an| an.selected_by.as_deref()))
                .unwrap_or("agent");
            let sdd = build_sdd_value(a.sdd.as_deref(), anchor_sdd, selected_by, has_sp_artifacts, &candidates)?;
            let title = a
                .title
                .clone()
                .or_else(|| active_anchor.as_ref().and_then(|an| an.query.clone()))
                .unwrap_or_else(|| format!("Eval {}", state.branch.as_deref().unwrap_or("workspace")));
            let eng_override = active_anchor.as_ref().map(|an| &an.engineering);
            let p = cmds::prepare_with_overrides(
                &req(
                    &home,
                    Obj::new().with("requirement", Value::Obj(Obj::new().with("title", title))).with("sdd", sdd).with("planned_paths", Value::Arr(planned)),
                ),
                anchor_base.as_deref(),
                eng_override,
            )?;
            p.result.get("task_id").js_string()
        }
    };

    // If reusing a task (e.g. after `--checkpoint`) and caller explicitly declared `--sdd`,
    // record an SDD update when different from the currently recorded SDD.
    if let Some(explicit_sdd) = a.sdd.as_deref() {
        let normalized = normalize_sdd_alias(explicit_sdd);
        let t_now = store::open_task(&home, &id)?;
        if !t_now.sdd().get("name").is_str(normalized) {
            let d = cmds::discover(&req(&home, Obj::new()))?;
            let candidates = d.result.get("sdd").as_arr().cloned().unwrap_or_default();
            let selected_by = a
                .by
                .as_deref()
                .or_else(|| active_anchor.as_ref().and_then(|an| an.selected_by.as_deref()))
                .unwrap_or("agent");
            let sdd_val = build_sdd_value(Some(explicit_sdd), None, selected_by, false, &candidates)?;
            // Protocol v1 requires SDD switches on an existing task to open a new Run via `resume`
            // (never `record` on an existing run, which rejects `sdd.selected`).
            cmds::resume(&req(
                &home,
                Obj::new()
                    .with("task_id", id.as_str())
                    .with("sdd", sdd_val)
                    .with("reason", "continue"),
            ))?;
        }
    }

    let captured = capture_artifacts(&home, &id, &a.artifacts)?;
    if let Some(by) = &a.approved_by {
        let mut ap = Obj::new()
            .with("decision", "approved")
            .with("by", by.as_str())
            .with(
                "note",
                if a.checkpoint {
                    "pre-code design approval recorded via nexum eval --checkpoint"
                } else {
                    "conversation approval recorded via nexum eval"
                },
            );
        // Bind to all currently registered artifacts so approval is tied to their exact digests.
        let t_now = store::open_task(&home, &id)?;
        let out_now = cmds::build_output(&t_now)?;
        let art_refs: Vec<Value> = out_now
            .get("artifacts")
            .as_arr()
            .cloned()
            .unwrap_or_default()
            .into_iter()
            .map(|x| Value::Obj(Obj::new().with("repo_id", x.get("repo_id").js_string()).with("path", x.get("path").js_string())))
            .collect();
        if !art_refs.is_empty() {
            ap.set("artifacts", Value::Arr(art_refs));
        }
        cmds::record(&req(&home, Obj::new().with("task_id", id.as_str()).with("type", "approval.recorded").with("data", Value::Obj(ap))))?;
    }

    // Pre-code checkpoint mode: keep the Run open without running final code checks or finalizing.
    if a.checkpoint {
        anchor::bind_task(&home, &id, false);
        let mut lines = vec![format!("Nexum Checkpoint recorded (task {id}, run remains open)")];
        if !captured.is_empty() {
            lines.push(format!("Artifacts: {}", captured.join(", ")));
        }
        if let Some(by) = &a.approved_by {
            lines.push(format!("Approval: recorded by {by} before code changes"));
        }
        let data = Obj::new()
            .with("task_id", id)
            .with("status", "checkpoint")
            .with("artifacts", Value::from(captured));
        return Ok((format!("{}\n", lines.join("\n")), data, false));
    }

    // Determine required runnable checks (portable probes, central registry, repo `.harness/config.yaml`,
    // and any ad-hoc `--check <id>=<cmd>` supplied by the agent).
    let task = store::open_task(&home, &id)?;
    let rid = task.input.get("home_repo").js_string();
    let base_for_task = task
        .input
        .get("repositories")
        .as_arr()
        .and_then(|arr| arr.iter().find(|r| r.get("id").is_str(&rid)))
        .and_then(|r| r.get("base_commit").as_str().map(String::from));
    let remote = state.remote.clone();
    let policy = match assets::tree_for_record(&task.engineering(), &home)? {
        Some(t) => assets::read_policy(&t)?,
        None => Value::Null,
    };
    let output_before = cmds::build_output(&task)?;
    let mut required_ids: Vec<String> = Vec::new();
    let mut matched_rules: Vec<String> = Vec::new();
    for p in output_before.get("policy").as_arr().cloned().unwrap_or_default() {
        let rname = p.get("rule").js_string();
        if !matched_rules.contains(&rname) {
            matched_rules.push(rname);
        }
        for c in p.get("checks").as_arr().cloned().unwrap_or_default() {
            let cid = c.get("id").js_string();
            if !required_ids.contains(&cid) {
                required_ids.push(cid);
            }
        }
    }
    // Also match live changed paths (relative to the task's true base_commit) and any keyword-matched
    // rules captured by `nexum context` in the local anchor.
    let task_changed = repo::changed_files(&home, base_for_task.as_deref())?;
    let mut all_paths = target_paths.clone();
    for f in &task_changed {
        if !all_paths.contains(f) {
            all_paths.push(f.clone());
        }
    }
    let changed_triples: Vec<(String, Option<String>, String)> =
        all_paths.iter().map(|p| (rid.clone(), remote.clone(), p.clone())).collect();
    for h in assets::policy_hints(&policy, &changed_triples) {
        let rname = h.get("rule").js_string();
        if !matched_rules.contains(&rname) {
            matched_rules.push(rname);
        }
        for c in h.get("require").get("checks").as_arr().cloned().unwrap_or_default() {
            let cid = c.js_string();
            if !required_ids.contains(&cid) {
                required_ids.push(cid);
            }
        }
    }
    if let Some(an) = &active_anchor {
        for rname in &an.matched_policies {
            if !matched_rules.contains(rname) {
                matched_rules.push(rname.clone());
            }
            if let Some(rule_obj) = policy.get("rules").as_arr().and_then(|arr| arr.iter().find(|r| r.get("id").is_str(rname))) {
                for c in rule_obj.get("require").get("checks").as_arr().cloned().unwrap_or_default() {
                    let cid = c.js_string();
                    if !required_ids.contains(&cid) {
                        required_ids.push(cid);
                    }
                }
            }
        }
    }
    // Always run repository-local `.harness/config.yaml` checks and baseline portable probes.
    for cid in assets::repo_check_ids(&home) {
        if !required_ids.contains(&cid) {
            required_ids.push(cid);
        }
    }
    for pid in assets::baseline_probe_ids(&policy, &rid, remote.as_deref()) {
        if !required_ids.contains(&pid) {
            required_ids.push(pid);
        }
    }

    let (active_waivers, _) = assets::partition_waivers(&home);
    let is_waived = |cid: &str| active_waivers.iter().any(|w| w.get("id").is_str(cid));
    let mut tree_ignore: Vec<String> = vec![".harness/specs/**".into(), "docs/superpowers/**".into()];
    for g in assets::tree_ignore_for_rules(&policy, &matched_rules) {
        if !tree_ignore.contains(&g) {
            tree_ignore.push(g);
        }
    }
    let now_tree = repo::content_tree_ignoring(&home, &tree_ignore);

    let mut to_run: Vec<Value> = Vec::new();
    let mut scheduled_ids: Vec<String> = Vec::new();
    for cid in &required_ids {
        if is_waived(cid) {
            continue;
        }
        let runnable = assets::registered_probe(&policy, cid, &rid, remote.as_deref()).is_some()
            || matches!(assets::registered_check(&policy, cid, &rid, remote.as_deref()), Ok(Some(_)))
            || assets::repo_check_command(&home, cid).is_some();
        if !runnable {
            continue;
        }
        let ran_on = task
            .events
            .iter()
            .rev()
            .find(|e| e.get("type").is_str("verification.completed") && e.get("data").get("repo_id").is_str(&rid) && e.get("data").get("check_id").is_str(cid))
            .and_then(|e| e.get("data").get("candidate").get("tree").as_str().map(String::from));
        if ran_on.is_none() || ran_on != now_tree {
            to_run.push(Value::Obj(Obj::new().with("id", cid.as_str()).with("repo_id", rid.as_str())));
            scheduled_ids.push(cid.clone());
        }
    }
    // Ad-hoc `--check <id>=<cmd>` commands passed by the native agent / caller.
    for (cid, cmd) in &a.checks {
        if !scheduled_ids.contains(cid) {
            to_run.push(Value::Obj(Obj::new().with("id", cid.as_str()).with("repo_id", rid.as_str()).with("command", cmd.as_str())));
            scheduled_ids.push(cid.clone());
        }
    }
    if let Some(rev) = &a.review {
        let note = a.note.clone().unwrap_or_else(|| "independent review recorded via nexum eval".into());
        to_run.push(Value::Obj(
            Obj::new()
                .with("id", "independent-review")
                .with("repo_id", rid.as_str())
                .with("agent", Value::Obj(Obj::new().with("result", rev.as_str()).with("note", note))),
        ));
    }

    let mut ran_lines: Vec<String> = Vec::new();
    let mut any_check_failed = false;
    if !to_run.is_empty() {
        let v = cmds::verify(&req(&home, Obj::new().with("task_id", id.as_str()).with("checks", Value::Arr(to_run))))?;
        for c in v.result.get("checks").as_arr().cloned().unwrap_or_default() {
            let res = c.get("result").js_string();
            if res != "passed" {
                any_check_failed = true;
            }
            let mut line = format!("  - {}: {} ({})", c.get("id").js_string(), res, c.get("command").as_str().unwrap_or(&c.get("source").js_string()));
            if res != "passed" {
                if let Some(t) = c.get("output_tail").as_str() {
                    let tail: Vec<&str> = t.lines().rev().take(6).collect();
                    line.push_str(&format!("\n      {}", tail.into_iter().rev().collect::<Vec<_>>().join("\n      ")));
                }
            }
            ran_lines.push(line);
        }
    }

    // Record delivery state relative to the task's true pre-work base commit.
    let task_now = store::open_task(&home, &id)?;
    let base = task_now
        .input
        .get("repositories")
        .as_arr()
        .and_then(|arr| arr.iter().find(|r| r.get("id").is_str(&rid)))
        .and_then(|r| r.get("base_commit").as_str().map(String::from));
    let delivery = if state.dirty {
        "uncommitted"
    } else if state.head.is_some() && state.head != base {
        "committed"
    } else {
        "unchanged"
    };
    let ddata = Obj::new()
        .with("repo_id", rid.as_str())
        .with("status", delivery)
        .with("commit", Value::from(if delivery == "committed" { state.head.clone() } else { None }))
        .with("branch", Value::from(state.branch.clone()));
    cmds::record(&req(&home, Obj::new().with("task_id", id.as_str()).with("type", "delivery.updated").with("data", Value::Obj(ddata))))?;

    let fin = cmds::finalize(&req(&home, Obj::new().with("task_id", id.as_str()).with("status", "finished")))?;
    let output = fin.result.get("output").clone();
    let chk = cmds::check(&req(&home, Obj::new().with("task_id", id.as_str())))?;
    let findings = chk
        .result
        .get("tasks")
        .as_arr()
        .and_then(|t| t.first().cloned())
        .map(|t| t.get("findings").as_arr().cloned().unwrap_or_default())
        .unwrap_or_default();
    let warnings: Vec<Value> = findings.iter().filter(|x| !x.get("level").is_str("info")).cloned().collect();
    let strict_fail = any_check_failed || !warnings.is_empty();

    anchor::bind_task(&home, &id, true);

    let final_task = store::open_task(&home, &id)?;
    let (project_checks, probe_checks, agent_checks) = check_coverage_counts(&final_task, &output);
    let md = render_markdown_summary(&final_task, &output, &findings);
    let text = if a.markdown {
        md.clone()
    } else {
        let mut lines = vec![format!("Nexum Eval complete (task {id}, status: {})", if strict_fail { "open" } else { "passed" })];
        if !ran_lines.is_empty() {
            lines.push("Checks run:".into());
            lines.extend(ran_lines);
        }
        if project_checks == 0 && probe_checks > 0 {
            lines.push(format!(
                "Coverage: static portable probes only ({probe_checks}); no project test check recorded (configure `.harness/config.yaml` `checks:` or pass `--check test=\"<cmd>\"`)"
            ));
        } else if project_checks + probe_checks + agent_checks > 0 {
            lines.push(format!(
                "Coverage: {project_checks} project/policy check(s), {probe_checks} portable probe(s), {agent_checks} agent review(s)"
            ));
        }
        for w in &warnings {
            lines.push(format!("Finding {}: {}", w.get("code").js_string(), w.get("message").js_string()));
        }
        lines.push(format!("Output: {}", relative(&home, &join(&[&store::task_dir(&home, &id), "output.yaml"]))));
        format!("{}\n", lines.join("\n"))
    };
    let data = Obj::new()
        .with("task_id", id)
        .with("status", if strict_fail { "open" } else { "passed" })
        .with("changed_files", Value::from(live_changed))
        .with("output", output)
        .with("findings", Value::Arr(findings))
        .with("markdown", md);
    Ok((text, data, strict_fail))
}

pub fn run_summary(args: &[String]) -> (String, i32) {
    let mut task_id: Option<String> = None;
    let mut json = false;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "-h" | "--help" | "help" => return (format!("{SUMMARY_USAGE}\n"), 0),
            "--markdown" => {}
            "--json" => json = true,
            "--task" => {
                i += 1;
                let Some(v) = args.get(i) else {
                    return (format!("error: --task needs a value\n{SUMMARY_USAGE}\n"), 2);
                };
                task_id = Some(v.clone());
            }
            other => return (format!("error: unknown argument {other:?}\n{SUMMARY_USAGE}\n"), 2),
        }
        i += 1;
    }
    let res: Result<(String, Obj)> = (|| {
        let h = home()?;
        let id = match task_id {
            Some(t) => t,
            None => find_open_or_latest_task(&h, false)?.ok_or_else(|| Error::NotFound("no Nexum task found in this repository".into()))?,
        };
        let task = store::open_task(&h, &id)?;
        let output = cmds::build_output(&task)?;
        let chk = cmds::check(&req(&h, Obj::new().with("task_id", id.as_str())))?;
        let findings = chk
            .result
            .get("tasks")
            .as_arr()
            .and_then(|t| t.first().cloned())
            .map(|t| t.get("findings").as_arr().cloned().unwrap_or_default())
            .unwrap_or_default();
        let md = render_markdown_summary(&task, &output, &findings);
        let data = Obj::new().with("task_id", id).with("markdown", md.clone()).with("output", output).with("findings", Value::Arr(findings));
        Ok((md, data))
    })();
    match res {
        Ok((_, data)) if json => (proto::ok_response("summary", Value::Obj(data), &[]), 0),
        Ok((md, _)) => (md, 0),
        Err(e) if json => (proto::error_response("summary", &e, &[]), e.exit_code()),
        Err(e) => (format!("error: {}\n", e.message()), e.exit_code()),
    }
}
