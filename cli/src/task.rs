use crate::config::NEXUM_DIR;
use crate::error::{guard, usage, Error, Result};
use crate::spec::{contract_digest, plan_digest};
use crate::util::{exists, git, git_buffer, git_out, join, js_trim, read_dir, read_json, read_text, relative, sha256, write_json};
use crate::value::{cmp_utf16, strict_eq, Obj, Value};

pub const CONTRACT_SCHEMA: &str = "nexum.task/v1";
pub const EVIDENCE_SCHEMA: &str = "nexum.evidence/v1";
pub const STATUSES: [&str; 7] = ["draft", "approved", "implementing", "verifying", "done", "blocked", "cancelled"];

pub fn is_terminal(s: &Value) -> bool {
    s.is_str("done") || s.is_str("cancelled")
}

pub fn is_status(s: &Value) -> bool {
    STATUSES.iter().any(|x| s.is_str(x))
}

fn transitions(from: &str) -> Option<&'static [&'static str]> {
    Some(match from {
        "draft" => &["approved", "implementing", "blocked", "cancelled"],
        "approved" => &["implementing", "draft", "blocked", "cancelled"],
        "implementing" => &["verifying", "draft", "blocked", "cancelled"],
        "verifying" => &["implementing", "done", "draft", "blocked", "cancelled"],
        "blocked" => &["draft", "approved", "implementing", "verifying", "cancelled"],
        "done" | "cancelled" => &[],
        _ => return None,
    })
}

pub fn tasks_dir(root: &str) -> String {
    join(&[root, NEXUM_DIR, "tasks"])
}

pub fn task_dir(root: &str, id: &str) -> String {
    join(&[&tasks_dir(root), id])
}

pub fn list_task_ids(root: &str) -> Result<Vec<String>> {
    let d = tasks_dir(root);
    if !exists(&d) {
        return Ok(Vec::new());
    }
    let mut ids: Vec<String> = read_dir(&d)
        .map_err(|e| crate::util::io_err(e, "scandir", &d))?
        .into_iter()
        .filter(|e| e.is_dir && exists(&join(&[&d, &e.name, "contract.json"])))
        .map(|e| e.name)
        .collect();
    ids.sort_by(|a, b| cmp_utf16(a, b));
    Ok(ids)
}

pub struct Files {
    pub spec: String,
    pub plan: String,
    pub review: String,
    pub evidence: String,
}

pub struct Task {
    pub id: String,
    pub dir: String,
    pub contract_path: String,
    pub contract: Value,
    pub files: Files,
    pub spec: Option<String>,
    pub plan: Option<String>,
    pub review: Option<String>,
    pub evidence: Option<Value>,
}

/// `x ? … : …` for file contents: an empty file is falsy.
pub fn truthy_text(t: &Option<String>) -> Option<&str> {
    t.as_deref().filter(|s| !s.is_empty())
}

fn read_opt(p: &str) -> Result<Option<String>> {
    if exists(p) {
        Ok(Some(read_text(p)?))
    } else {
        Ok(None)
    }
}

pub fn load_task(root: &str, id: Option<&str>) -> Result<Task> {
    let id = match id {
        Some(i) if !i.is_empty() => i,
        _ => return usage("task id is required"),
    };
    let dir = task_dir(root, id);
    let contract_path = join(&[&dir, "contract.json"]);
    if !exists(&contract_path) {
        return usage(format!("no task \"{id}\" (expected {})", relative(root, &contract_path)));
    }
    let contract = read_json(&contract_path)?;
    let files = Files {
        spec: join(&[&dir, "spec.md"]),
        plan: join(&[&dir, "plan.md"]),
        review: join(&[&dir, "review.md"]),
        evidence: join(&[&dir, "evidence.json"]),
    };
    let spec = read_opt(&files.spec)?;
    let plan = read_opt(&files.plan)?;
    let review = read_opt(&files.review)?;
    let evidence = if exists(&files.evidence) { Some(read_json(&files.evidence)?) } else { None };
    Ok(Task { id: id.to_string(), dir, contract_path, contract, files, spec, plan, review, evidence })
}

pub fn save_contract(task: &Task) -> Result<()> {
    write_json(&task.contract_path, &task.contract)
}

pub struct Digests {
    pub spec_digest: Option<String>,
    pub plan_digest: Option<String>,
}

pub fn current_digests(task: &Task) -> Result<Digests> {
    let spec_digest = truthy_text(&task.spec).map(contract_digest);
    let plan_digest = match truthy_text(&task.plan) {
        Some(p) if task.contract.p("profile")?.p("knobs")?.p("plan")?.is_str("file") => Some(plan_digest(p)),
        _ => None,
    };
    Ok(Digests { spec_digest, plan_digest })
}

pub struct Approval {
    pub required: bool,
    pub valid: bool,
    pub stale: bool,
    pub reason: Option<String>,
    pub plan_changed: bool,
}

pub fn approval_state(task: &Task) -> Result<Approval> {
    let a = task.contract.p("approval")?;
    let required = if a.truthy() { a.get("required").truthy() } else { false };
    if !required {
        return Ok(Approval { required: false, valid: true, stale: false, reason: None, plan_changed: false });
    }
    let records = a.get("records").or(Value::Arr(vec![]));
    let n = a.p("records")?.p("length").map(|_| ())?;
    let _ = n;
    let last = records.as_arr().and_then(|r| r.last()).cloned().unwrap_or(Value::Undefined);
    if !last.truthy() {
        return Ok(Approval {
            required: true,
            valid: false,
            stale: false,
            reason: Some("no approval recorded".into()),
            plan_changed: false,
        });
    }
    let cur = current_digests(task)?;
    // Approval binds the spec's contract sections only. Plan edits after approval are the
    // agent's execution detail: they are recorded and reported, never a new human gate.
    let plan_changed = !strict_eq(&last.p("plan_digest")?.or(Value::Null), &Value::from(cur.plan_digest.clone()).or(Value::Null));
    if !strict_eq(last.get("spec_digest"), &Value::from(cur.spec_digest.clone())) {
        return Ok(Approval {
            required: true,
            valid: false,
            stale: true,
            reason: Some("changed since approval: spec.md contract sections".into()),
            plan_changed,
        });
    }
    Ok(Approval { required: true, valid: true, stale: false, reason: None, plan_changed })
}

// ---- candidate fingerprint --------------------------------------------------------------------

fn exclude() -> String {
    format!(":(exclude){NEXUM_DIR}")
}

pub fn head_commit(root: &str) -> Result<Option<String>> {
    Ok(git(root, &["rev-parse", "--verify", "-q", "HEAD"], true)?.filter(|s| !s.is_empty()).map(|s| js_trim(&s).to_string()))
}

fn untracked(root: &str) -> Result<Vec<String>> {
    let ex = exclude();
    let out = git_out(root, &["ls-files", "--others", "--exclude-standard", "-z", "--", ".", &ex])?;
    let mut files: Vec<String> = out.split('\0').filter(|s| !s.is_empty()).map(String::from).collect();
    files.sort_by(|a, b| cmp_utf16(a, b));
    Ok(files)
}

/// `{ head, dirty, worktree_digest, untracked }`
pub fn candidate(root: &str) -> Result<Value> {
    let ex = exclude();
    let head = head_commit(root)?;
    let diff = if head.is_some() { git_buffer(root, &["diff", "--binary", "HEAD", "--", ".", &ex])? } else { Vec::new() };
    let staged =
        if head.is_some() { Vec::new() } else { git_buffer(root, &["diff", "--binary", "--cached", "--", ".", &ex])? };
    let files = untracked(root)?;
    let mut buf: Vec<u8> = Vec::new();
    buf.extend_from_slice(&diff);
    buf.extend_from_slice(&staged);
    for f in &files {
        buf.extend_from_slice(format!("\0untracked:{f}\0").as_bytes());
        if let Ok(bytes) = std::fs::read(join(&[root, f])) {
            buf.extend_from_slice(&bytes);
        }
    }
    let dirty = !diff.is_empty() || !staged.is_empty() || !files.is_empty();
    Ok(Value::Obj(
        Obj::new()
            .with("head", Value::from(head))
            .with("dirty", dirty)
            .with("worktree_digest", sha256(&buf))
            .with("untracked", files.len()),
    ))
}

pub fn same_candidate(a: &Value, b: &Value) -> bool {
    a.truthy() && b.truthy() && strict_eq(a.get("head"), b.get("head")) && strict_eq(a.get("worktree_digest"), b.get("worktree_digest"))
}

pub fn changed_files(root: &str, base: &Value) -> Result<Vec<String>> {
    let ex = exclude();
    let tracked = if base.truthy() {
        let b = base.js_string();
        git_out(root, &["diff", "--name-only", "-z", &b, "--", ".", &ex])?
    } else {
        git_out(root, &["ls-files", "-z", "--", ".", &ex])?
    };
    let mut all: Vec<String> = Vec::new();
    for f in tracked.split('\0').filter(|s| !s.is_empty()).map(String::from).chain(untracked(root)?) {
        if !all.contains(&f) {
            all.push(f);
        }
    }
    all.sort_by(|a, b| cmp_utf16(a, b));
    Ok(all)
}

// ---- lifecycle --------------------------------------------------------------------------------

pub fn transition(task: &mut Task, to: &str, reason: Value, at: &str, by: Value) -> Result<()> {
    let from = task.contract.p("lifecycle")?.p("status")?.clone();
    if !STATUSES.contains(&to) {
        return usage(format!("unknown status: {to}"));
    }
    if from.is_str(to) {
        return Ok(());
    }
    let allowed = transitions(&from.js_string())
        .ok_or_else(|| Error::Type("Cannot read properties of undefined (reading 'includes')".into()))?;
    if !allowed.contains(&to) {
        return guard(format!("cannot move {} from {} to {to}", task.id, from.js_string()));
    }
    let lifecycle = task.contract.p_mut("lifecycle")?;
    if from.is_str("blocked") && to != "cancelled" && to != "draft" {
        let prev = lifecycle.get("blocked_from").clone();
        let ladder = ["draft", "approved", "implementing", "verifying"];
        let idx = |s: &str| ladder.iter().position(|x| *x == s).map(|i| i as i64).unwrap_or(-1);
        if prev.truthy() && idx(to) > idx(&prev.js_string()) {
            let p = prev.js_string();
            return guard(format!("{} was blocked while {p}; resume to {p} (or earlier), not {to}", task.id));
        }
    }
    if to == "blocked" && !reason.truthy() {
        return guard("blocking a task requires --reason");
    }
    if to == "blocked" {
        lifecycle.set("blocked_from", from.clone())?;
    } else if from.is_str("blocked") {
        if let Some(o) = lifecycle.as_obj_mut() {
            o.remove("blocked_from");
        }
    }
    lifecycle.set("status", to)?;
    let entry = Obj::new().with("at", at).with("from", from).with("to", to).with("reason", reason).with("by", by);
    match lifecycle.p_mut("history")? {
        Value::Arr(h) => h.push(Value::Obj(entry)),
        _ => return Err(Error::Type("task.contract.lifecycle.history.push is not a function".into())),
    }
    Ok(())
}
