#![allow(unused_imports)]
use super::*;
use crate::assets::Assets;
use crate::repo::HARNESS_DIR;
use crate::util::{io_err, mkdir_p, now_iso, read_text};
use crate::value::strict_eq;
use super::verify::{aggregate, task_tree_ignore};

/// output.yaml as a pure function of input.yaml and all Run events (D6).
pub fn build_output(task: &Task) -> Result<Value> {
    let runs = task.runs();
    let last = runs.last().ok_or_else(|| Error::InvalidTask(format!("task {} has no Run", task.id)))?;
    let run_values: Vec<Value> = runs
        .iter()
        .map(|r| {
            let d = r.started.get("data");
            Value::Obj(
                Obj::new()
                    .with("run_id", r.run_id.as_str())
                    .with("retry_of", d.get("retry_of").or(Value::Null))
                    .with("reason", d.get("reason").js_string())
                    .with("host", d.get("host").get("name").or(Value::Null))
                    .with("started_at", r.started.get("timestamp").clone())
                    .with("status", r.status()),
            )
        })
        .collect();
    let mut repos = Vec::new();
    for r in task.input.get("repositories").as_arr().cloned().unwrap_or_default() {
        let rid = r.get("id").js_string();
        let delivery = task.events.iter().rev().find(|e| e.get("type").is_str("delivery.updated") && e.get("data").get("repo_id").is_str(&rid));
        let observed = task.events.iter().rev().find(|e| e.get("type").is_str("repo.observed") && e.get("data").get("repo_id").is_str(&rid));
        let (status, pr, commit, ev) = match (delivery, observed) {
            (Some(d), _) => {
                let dd = d.get("data");
                (dd.get("status").js_string(), dd.get("pr").or(Value::Null), dd.get("commit").or(Value::Null), Some(d))
            }
            (None, Some(o)) => {
                let od = o.get("data");
                let head = od.get("head").or(Value::Null);
                let st = if od.get("dirty").truthy() {
                    "uncommitted"
                } else if !strict_eq(&head, &r.get("base_commit").or(Value::Null)) {
                    "committed"
                } else {
                    "unchanged"
                };
                (st.to_string(), Value::Null, if st == "committed" { head } else { Value::Null }, Some(o))
            }
            _ => ("unknown".to_string(), Value::Null, Value::Null, None),
        };
        repos.push(Value::Obj(
            Obj::new()
                .with("id", rid.as_str())
                .with("delivery_status", status)
                .with("pr", pr)
                .with("commit", commit)
                .with("evidence_ref", Value::from(ev.map(store::evidence_ref))),
        ));
    }
    let mut artifacts: Vec<(String, String, Value)> = Vec::new();
    // (event index, repo_id, path, digest) of every registration, and the approval events
    let mut registrations: Vec<(usize, String, String, Value)> = Vec::new();
    let mut approval_events: Vec<(usize, &Value)> = Vec::new();
    // latest verification per (repo_id, check_id): event index
    let mut checks: Vec<(String, String, usize)> = Vec::new();
    for (i, e) in task.events.iter().enumerate() {
        let d = e.get("data");
        match e.get("type").as_str() {
            Some("artifact.registered") => {
                let k = (d.get("repo_id").js_string(), d.get("path").js_string());
                let v = Value::Obj(
                    Obj::new()
                        .with("repo_id", k.0.as_str())
                        .with("path", k.1.as_str())
                        .with("title", d.get("title").js_string())
                        .with("digest", d.get("digest").clone())
                        .with("commit", d.get("commit").or(Value::Null))
                        .with("evidence_ref", store::evidence_ref(e)),
                );
                registrations.push((i, k.0.clone(), k.1.clone(), d.get("digest").clone()));
                match artifacts.iter_mut().find(|(a, b, _)| *a == k.0 && *b == k.1) {
                    Some(slot) => slot.2 = v,
                    None => artifacts.push((k.0, k.1, v)),
                }
            }
            Some("approval.recorded") => approval_events.push((i, e)),
            Some("verification.completed") => {
                let k = (d.get("repo_id").js_string(), d.get("check_id").js_string());
                match checks.iter_mut().find(|(a, b, _)| *a == k.0 && *b == k.1) {
                    Some(slot) => slot.2 = i,
                    None => checks.push((k.0, k.1, i)),
                }
            }
            _ => {}
        }
    }
    let approvals: Vec<Value> = approval_events
        .iter()
        .enumerate()
        .map(|(n, (i, e))| {
            let d = e.get("data");
            let state = approval_state(*i, d, &approval_events[n + 1..], &registrations);
            let arts: Vec<Value> = approval_artifacts(d)
                .into_iter()
                .map(|(r, p, dg)| Value::Obj(Obj::new().with("repo_id", r.as_str()).with("path", p.as_str()).with("digest", dg)))
                .collect();
            Value::Obj(
                Obj::new()
                    .with("decision", d.get("decision").js_string())
                    .with("by", d.get("by").js_string())
                    .with("artifacts", Value::Arr(arts))
                    .with("state", state)
                    .with("evidence_ref", store::evidence_ref(e)),
            )
        })
        .collect();
    let checks: Vec<Value> = checks
        .iter()
        .map(|(rid, cid, i)| {
            let e = &task.events[*i];
            let d = e.get("data");
            Value::Obj(
                Obj::new()
                    .with("id", cid.as_str())
                    .with("repo_id", rid.as_str())
                    .with("source", d.get("check_source").js_string())
                    .with("result", d.get("result").js_string())
                    .with("current", Value::from(check_current(task, *i, rid, d)))
                    .with("evidence_ref", store::evidence_ref(e)),
            )
        })
        .collect();
    let mut status = aggregate(checks.iter().map(|c| c.get("result").js_string()).collect());
    if status == "passed" && checks.iter().any(|c| matches!(c.get("current"), Value::Bool(false))) {
        status = "partial";
    }
    let assurance = assurance(checks.iter().map(|c| c.get("source").js_string()).collect());
    let policy = policy_obligations(task, &checks, &approvals);
    Ok(Value::Obj(
        Obj::new()
            .with("kind", store::OUTPUT_KIND)
            .with("version", 1i64)
            .with("task_id", task.id.as_str())
            .with("run_id", last.run_id.as_str())
            .with("execution_status", last.status())
            .with("runs", Value::Arr(run_values))
            .with("engineering", task.engineering())
            .with("sdd", task.sdd())
            .with("repositories", Value::Arr(repos))
            .with("artifacts", Value::Arr(artifacts.into_iter().map(|a| a.2).collect()))
            .with("approvals", Value::Arr(approvals))
            .with("verification", Value::Obj(Obj::new().with("status", status).with("assurance", assurance).with("checks", Value::Arr(checks))))
            .with("policy", Value::Arr(policy)),
    ))
}

/// Per matched rule (`policy.matched` events), whether its obligations are met by the evidence:
/// each required check passed on the current code, a current approval exists, the selected SDD
/// is one the rule accepts. `null` where the rule does not ask for it. Informational (D3);
/// `review` is reported as required, not evaluated.
fn policy_obligations(task: &Task, checks: &[Value], approvals: &[Value]) -> Vec<Value> {
    let sdd_name = task.sdd().get("name").js_string();
    let approved = approvals.iter().any(|a| a.get("decision").is_str("approved") && a.get("state").is_str("current"));
    let mut seen: Vec<(String, String)> = Vec::new();
    let mut out = Vec::new();
    for e in task.events.iter().filter(|e| e.get("type").is_str("policy.matched")) {
        let d = e.get("data");
        let key = (d.get("rule").js_string(), d.get("repo_id").js_string());
        if seen.contains(&key) {
            continue;
        }
        seen.push(key.clone());
        let req = d.get("require");
        let check_items: Vec<Value> = req
            .get("checks")
            .as_arr()
            .cloned()
            .unwrap_or_default()
            .iter()
            .map(|id| {
                let id = id.js_string();
                let passed = checks.iter().any(|c| c.get("id").is_str(&id) && c.get("repo_id").is_str(&key.1) && c.get("result").is_str("passed") && !matches!(c.get("current"), Value::Bool(false)));
                Value::Obj(Obj::new().with("id", id.as_str()).with("passed", passed))
            })
            .collect();
        let approval = match req.get("approval").as_str() {
            Some("before_code") | Some("before_merge") => Value::from(approved),
            _ => Value::Null,
        };
        let sdd = match req.get("sdd").as_arr() {
            Some(a) if !a.is_empty() => Value::from(a.iter().any(|x| x.is_str(&sdd_name))),
            _ => Value::Null,
        };
        let review_required = req.get("review").is_str("independent");
        let review_met = !review_required
            || checks.iter().any(|c| {
                let cid = c.get("id").js_string();
                (cid == "independent-review" || cid.ends_with("-review"))
                    && c.get("repo_id").is_str(&key.1)
                    && c.get("result").is_str("passed")
                    && !matches!(c.get("current"), Value::Bool(false))
            });
        let met = check_items.iter().all(|c| c.get("passed").truthy())
            && !matches!(approval, Value::Bool(false))
            && !matches!(sdd, Value::Bool(false))
            && review_met;
        out.push(Value::Obj(
            Obj::new()
                .with("rule", key.0.as_str())
                .with("repo_id", key.1.as_str())
                .with("trigger", d.get("trigger").js_string())
                .with("checks", Value::Arr(check_items))
                .with("approval", approval)
                .with("sdd", sdd)
                .with("review", req.get("review").or(Value::Null))
                .with("status", if met { "met" } else { "open" })
                .with("evidence_ref", store::evidence_ref(e)),
        ));
    }
    out
}

/// The output as Core wrote it before Policy obligations were derived (no `policy`).
pub(super) fn without_policy(output: &Value) -> Value {
    let mut o = output.clone();
    if let Value::Obj(m) = &mut o {
        m.remove("policy");
    }
    o
}

/// The output as pre-release builds wrote it, before evidence state existed.
pub(super) fn without_evidence_state(output: &Value) -> Value {
    let mut o = without_policy(output);
    let strip = |v: &mut Value, keys: &[&str]| {
        if let Value::Obj(m) = v {
            for k in keys {
                m.remove(k);
            }
        }
    };
    if let Value::Obj(m) = &mut o {
        if let Some(Value::Arr(a)) = m.get_mut("approvals") {
            a.iter_mut().for_each(|x| strip(x, &["artifacts", "state"]));
        }
        if let Some(ver) = m.get_mut("verification") {
            strip(ver, &["assurance"]);
            if let Value::Obj(vm) = ver {
                if let Some(Value::Arr(a)) = vm.get_mut("checks") {
                    a.iter_mut().for_each(|x| strip(x, &["current"]));
                }
            }
        }
    }
    o
}

/// (repo_id, path, digest) of the artifacts an approval event was bound to.
pub(super) fn approval_artifacts(d: &Value) -> Vec<(String, String, Value)> {
    d.get("artifacts").as_arr().cloned().unwrap_or_default().iter().map(|a| (a.get("repo_id").js_string(), a.get("path").js_string(), a.get("digest").or(Value::Null))).collect()
}

/// `superseded` when a later decision covers the same artifacts (or both cover none);
/// `artifacts_changed` when one of its artifacts was registered again with other content after
/// the decision; otherwise `current`. Pure function of the events (D6).
fn approval_state(at: usize, d: &Value, later: &[(usize, &Value)], registrations: &[(usize, String, String, Value)]) -> &'static str {
    let mine = approval_artifacts(d);
    let superseded = later.iter().any(|(_, e)| {
        let theirs = approval_artifacts(e.get("data"));
        (mine.is_empty() && theirs.is_empty()) || theirs.iter().any(|(r, p, _)| mine.iter().any(|(r2, p2, _)| r == r2 && p == p2))
    });
    if superseded {
        return "superseded";
    }
    let changed = mine.iter().any(|(r, p, dg)| registrations.iter().any(|(j, r2, p2, d2)| *j > at && r == r2 && p == p2 && !strict_eq(d2, dg)));
    if changed {
        "artifacts_changed"
    } else {
        "current"
    }
}

/// Does a verification still describe the code? Compared with the latest observation of its
/// repository recorded after it: `Some(true)` same content tree, `Some(false)` the code changed,
/// `None` when either side has no content tree (no later observation yet, or older events).
fn check_current(task: &Task, at: usize, repo_id: &str, d: &Value) -> Option<bool> {
    let tree = d.get("candidate").get("tree").as_str()?.to_string();
    let observed = task.events[at + 1..]
        .iter()
        .rev()
        .find(|e| e.get("type").is_str("repo.observed") && e.get("data").get("repo_id").is_str(repo_id))?;
    let obs_tree = observed.get("data").get("tree").as_str()?;
    Some(obs_tree == tree)
}

/// The weakest evidence source among the checks: `ci` > `program` > `manual` > `agent`; `none`
/// without checks. It says what the verification status ultimately rests on.
fn assurance(sources: Vec<String>) -> &'static str {
    let rank = |s: &str| match s {
        "ci" => 3,
        "program" => 2,
        "manual" => 1,
        _ => 0,
    };
    match sources.iter().map(|s| rank(s)).min() {
        None => "none",
        Some(3) => "ci",
        Some(2) => "program",
        Some(1) => "manual",
        Some(_) => "agent",
    }
}

pub fn finalize(req: &Request) -> Result<Out> {
    req.allow(&["task_id", "run_id", "status", "rebuild", "paths"])?;
    let (_home, _id, _lock, mut task) = open_for_write(req)?;
    let mut warnings = Vec::new();
    if !req.bool("rebuild") {
        let run_id = task.open_run(req.str("run_id").as_deref())?;
        let status = req.str("status").unwrap_or_else(|| "finished".into());
        if !["finished", "failed", "abandoned"].contains(&status.as_str()) {
            return usage("status must be finished, failed or abandoned");
        }
        let loc = locate(&task, &req.strings("paths")?)?;
        let tree_ignore = task_tree_ignore(&task);
        for l in &loc {
            match &l.state {
                Some(s) => {
                    let cand = repo::candidate_ignoring(&s.root, &tree_ignore)?;
                    let mut obs = Obj::new()
                        .with("repo_id", l.id.as_str())
                        .with("head", cand.get("head").clone())
                        .with("branch", Value::from(s.branch.clone()))
                        .with("dirty", cand.get("dirty").clone())
                        .with("worktree_digest", cand.get("worktree_digest").clone());
                    if let Some(t) = cand.get("tree").as_str() {
                        obs.set("tree", Value::from(t));
                    }
                    store::append_event(&mut task, &run_id, "repo.observed", "core", Value::Obj(obs))?;
                }
                None => warnings.push(format!("repository {} was not observed: {}", l.id, l.note.clone().unwrap_or_default())),
            }
        }
        store::append_event(&mut task, &run_id, "run.finished", "core", Value::Obj(Obj::new().with("status", status.as_str()).with("note", Value::Null)))?;
    }
    let output = build_output(&task)?;
    let path = join(&[&task.dir, "output.yaml"]);
    store::write_yaml(&path, &output)?;
    Ok(Out {
        result: Value::Obj(Obj::new().with("output_path", relative(&task.home, &path)).with("output", output)),
        warnings,
    })
}

// ---- check -------------------------------------------------------------------------------------

