//! Eval & Summary Engine (`nexum eval` and `nexum summary`):
//! Runs portable rule probes + registered/repo checks, binds results to a scoped code tree
//! (honoring `tree_ignore`), updates `.harness/tasks/<id>/output.yaml`, runs Fail-closed checks,
//! and renders human-readable PR Delivery Evidence Markdown cards.

use crate::assets;
use crate::cmds;
use crate::error::{Error, Result};
use crate::proto::{self, Request};
use crate::repo;
use crate::store;
use crate::util::{cwd, exists, find_repo_root, join, read_bytes, read_dir, read_text, relative, resolve, sha256};
use crate::value::{Obj, Value};

const EVAL_USAGE: &str = "nexum eval [--paths <file>...] [--task <id>] [--title <text>] [--approved-by <name>] [--review passed|failed --note <text>] [--markdown] [--strict] [--json]";
const SUMMARY_USAGE: &str = "nexum summary [--task <id>] [--markdown] [--json]";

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

fn capture_artifacts(home: &str, task_id: &str) -> Result<Vec<String>> {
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
    let art_dir = join(&[&task.dir, "artifacts"]);
    if let Ok(entries) = read_dir(&art_dir) {
        for e in entries.into_iter().filter(|e| !e.is_dir) {
            candidates.push(relative(home, &join(&[&art_dir, &e.name])));
        }
    }
    let lite_specs_dir = join(&[home, ".harness", "specs"]);
    if let Ok(entries) = read_dir(&lite_specs_dir) {
        for e in entries.into_iter().filter(|e| !e.is_dir && e.name.ends_with(".md")) {
            candidates.push(relative(home, &join(&[&lite_specs_dir, &e.name])));
        }
    }
    for f in repo::changed_files(home, base.as_deref())? {
        if (f.starts_with("docs/superpowers/specs/") || f.starts_with("docs/superpowers/plans/")) && f.ends_with(".md") {
            candidates.push(f);
        }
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

fn detect_superpowers_version() -> Option<String> {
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
    let warnings: Vec<&Value> = findings.iter().filter(|f| !f.get("level").is_str("info")).collect();
    let all_met = warnings.is_empty() && policies.iter().all(|p| p.get("status").is_str("met"));
    let pol_names: Vec<String> = policies.iter().map(|p| p.get("rule").js_string()).collect();
    let headline = if pol_names.is_empty() {
        let badge = if !warnings.is_empty() {
            "⚠️ OPEN ITEMS"
        } else if checks.is_empty() {
            "ℹ️ RECORDED (no checks configured)"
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
    approved_by: Option<String>,
    review: Option<String>,
    note: Option<String>,
    markdown: bool,
    strict: bool,
    json: bool,
    help: bool,
}

fn parse_eval_args(args: &[String]) -> Result<EvalArgs> {
    let mut out = EvalArgs {
        paths: Vec::new(),
        task: None,
        title: None,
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
            "--json" => out.json = true,
            "--paths" => {
                while i + 1 < args.len() && !args[i + 1].starts_with("--") {
                    i += 1;
                    out.paths.extend(args[i].split(',').map(|s| s.trim().to_string()).filter(|s| !s.is_empty()));
                }
            }
            "--task" => {
                i += 1;
                out.task = Some(args.get(i).ok_or_else(|| Error::Usage("--task needs a value".into()))?.clone());
            }
            "--title" => {
                i += 1;
                out.title = Some(args.get(i).ok_or_else(|| Error::Usage("--title needs a value".into()))?.clone());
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

fn execute_eval(a: &EvalArgs) -> Result<(String, Obj, bool)> {
    let home = home()?;
    let state = repo::observe(&home)?.ok_or_else(|| Error::Usage(format!("{home} is not inside a git repository")))?;
    let mut target_paths: Vec<String> = a.paths.iter().map(|p| relative(&home, &resolve(&[&cwd(), p]))).collect();
    for f in repo::changed_files(&home, None)? {
        if !target_paths.contains(&f) {
            target_paths.push(f);
        }
    }

    // Reuse an open task, resume the latest task on the same base commit (so re-running `nexum eval`
    // after fixing a check keeps one task directory with Run 2 `retry_of`), or create a new task.
    let reusable = match find_open_or_latest_task(&home, true)? {
        Some(tid) => Some((tid, false)),
        None => match find_open_or_latest_task(&home, false)? {
            Some(tid) => {
                let t = store::open_task(&home, &tid)?;
                let rid = t.input.get("home_repo").js_string();
                let base = t
                    .input
                    .get("repositories")
                    .as_arr()
                    .and_then(|arr| arr.iter().find(|r| r.get("id").is_str(&rid)))
                    .and_then(|r| r.get("base_commit").as_str().map(String::from));
                if base == state.head {
                    Some((tid, true))
                } else {
                    None
                }
            }
            None => None,
        },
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
            let suggestion = d.result.get("sdd_suggestion");
            let sdd = if suggestion.get("name").is_str("superpowers") && detect_superpowers_version().is_some() {
                let mut o = Obj::new()
                    .with("source", "third_party")
                    .with("name", "superpowers")
                    .with("entry", "superpowers:brainstorming")
                    .with("selected_by", "agent")
                    .with("reason", "eval auto-detected host superpowers");
                if let Some(v) = detect_superpowers_version() {
                    o.set("version", Value::from(v));
                }
                Value::Obj(o)
            } else if let Some(c) = candidates.iter().find(|c| c.get("name").is_str("lite")).or_else(|| candidates.first()) {
                Value::Obj(
                    Obj::new()
                        .with("source", c.get("source").js_string())
                        .with("name", c.get("name").js_string())
                        .with("selected_by", "agent")
                        .with("reason", "eval standalone capture"),
                )
            } else {
                Value::Obj(
                    Obj::new()
                        .with("source", "third_party")
                        .with("name", "external")
                        .with("entry", "external:sdd")
                        .with("selected_by", "agent")
                        .with("reason", "eval standalone capture"),
                )
            };
            let title = a.title.clone().unwrap_or_else(|| format!("Eval {}", state.branch.as_deref().unwrap_or("workspace")));
            let p = cmds::prepare(&req(
                &home,
                Obj::new().with("requirement", Value::Obj(Obj::new().with("title", title))).with("sdd", sdd).with("planned_paths", Value::Arr(planned)),
            ))?;
            p.result.get("task_id").js_string()
        }
    };

    let _ = capture_artifacts(&home, &id)?;
    if let Some(by) = &a.approved_by {
        let mut ap = Obj::new().with("decision", "approved").with("by", by.as_str()).with("note", "conversation approval recorded via nexum eval");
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

    // Determine required runnable checks (portable probes, central registry, or repo `.harness/config.yaml` checks).
    let task = store::open_task(&home, &id)?;
    let rid = task.input.get("home_repo").js_string();
    let remote = state.remote.clone();
    let policy = match assets::tree_for_record(&task.engineering(), &home)? {
        Some(t) => assets::read_policy(&t)?,
        None => Value::Null,
    };
    let output_before = cmds::build_output(&task)?;
    let mut required_ids: Vec<String> = Vec::new();
    let mut matched_rules: Vec<String> = Vec::new();
    for p in output_before.get("policy").as_arr().cloned().unwrap_or_default() {
        matched_rules.push(p.get("rule").js_string());
        for c in p.get("checks").as_arr().cloned().unwrap_or_default() {
            let cid = c.get("id").js_string();
            if !required_ids.contains(&cid) {
                required_ids.push(cid);
            }
        }
    }
    // Also match live changed paths in case prepare ran before files were created.
    let changed_triples: Vec<(String, Option<String>, String)> =
        target_paths.iter().map(|p| (rid.clone(), remote.clone(), p.clone())).collect();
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
    // Always run repository-local `.harness/config.yaml` checks and baseline portable probes
    // so standard Lite tasks (with no high-risk policy match) still produce real program evidence.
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
    let tree_ignore = assets::tree_ignore_for_rules(&policy, &matched_rules);
    let now_tree = repo::content_tree_ignoring(&home, &tree_ignore);

    let mut to_run: Vec<Value> = Vec::new();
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

    // Record delivery state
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

    let final_task = store::open_task(&home, &id)?;
    let md = render_markdown_summary(&final_task, &output, &findings);
    let text = if a.markdown {
        md.clone()
    } else {
        let mut lines = vec![format!("Nexum Eval complete (task {id}, status: {})", if strict_fail { "open" } else { "passed" })];
        if !ran_lines.is_empty() {
            lines.push("Checks run:".into());
            lines.extend(ran_lines);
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
