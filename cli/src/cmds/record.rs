#![allow(unused_imports)]
use super::*;
use crate::assets::Assets;
use crate::repo::HARNESS_DIR;
use crate::util::{io_err, mkdir_p, now_iso, read_text};
use crate::value::strict_eq;

pub fn register(req: &Request) -> Result<Out> {
    req.allow(&["task_id", "run_id", "artifacts", "paths"])?;
    let (_home, _id, _lock, mut task) = open_for_write(req)?;
    let run_id = task.open_run(req.str("run_id").as_deref())?;
    let loc = locate(&task, &req.strings("paths")?)?;
    let items = req.get("artifacts").as_arr().cloned().filter(|a| !a.is_empty()).ok_or_else(|| Error::Usage("artifacts must be a non-empty list".into()))?;
    let mut prepared = Vec::new();
    for a in &items {
        allow_keys(a, "artifacts[]", &["repo_id", "path", "title", "kind"])?;
        let repo_id = a.get("repo_id").as_str().map(String::from).unwrap_or_else(|| task.input.get("home_repo").js_string());
        let path = a.get("path").as_str().filter(|s| !s.is_empty()).ok_or_else(|| Error::Usage("artifacts[].path is required".into()))?.to_string();
        let title = a.get("title").as_str().filter(|s| !s.is_empty()).ok_or_else(|| Error::Usage("artifacts[].title is required".into()))?.to_string();
        let (rel, digest, commit) = file_artifact(&loc, &repo_id, &path)?;
        let digest = digest.ok_or_else(|| Error::NotFound(format!("artifact {rel} does not exist in {repo_id}")))?;
        prepared.push(
            Obj::new()
                .with("repo_id", repo_id.as_str())
                .with("path", rel.as_str())
                .with("title", title.as_str())
                .with("kind", a.get("kind").or(Value::Null))
                .with("digest", digest.as_str())
                .with("commit", Value::from(commit)),
        );
    }
    let mut events = Vec::new();
    for p in prepared {
        events.push(store::append_event(&mut task, &run_id, "artifact.registered", "agent", Value::Obj(p))?);
    }
    let mut warnings = Vec::new();
    let hints = note_changed_policy(&mut task, &run_id, &loc, &mut warnings)?;
    Ok(Out { result: Value::Obj(Obj::new().with("run_id", run_id.as_str()).with("events", Value::Arr(events)).with("policy_hints", Value::Arr(hints))), warnings })
}

pub fn record(req: &Request) -> Result<Out> {
    req.allow(&["task_id", "run_id", "type", "data", "source", "paths"])?;
    let (_home, _id, _lock, mut task) = open_for_write(req)?;
    let run_id = task.open_run(req.str("run_id").as_deref())?;
    let ty = req.str("type").ok_or_else(|| Error::Usage("type is required".into()))?;
    let source = req.str("source").unwrap_or_else(|| "agent".into());
    if !["agent", "user", "host", "ci"].contains(&source.as_str()) {
        return usage("source must be agent, user, host or ci");
    }
    let d = req.get("data");
    let repo_ids = task.repo_ids();
    let data = match ty.as_str() {
        "approval.recorded" => {
            allow_keys(d, "data", &["decision", "by", "note", "artifacts"])?;
            let decision = d.get("decision").js_string();
            if !["approved", "changes_requested", "rejected"].contains(&decision.as_str()) {
                return usage("data.decision must be approved, changes_requested or rejected");
            }
            let by = d.get("by").as_str().filter(|s| !s.is_empty()).ok_or_else(|| Error::Usage("data.by is required: the person who decided in this conversation".into()))?;
            let loc = locate(&task, &req.strings("paths")?)?;
            let wanted: Vec<(String, String)> = match d.get("artifacts") {
                Value::Arr(a) => a
                    .iter()
                    .map(|x| {
                        allow_keys(x, "data.artifacts[]", &["repo_id", "path"])?;
                        Ok((x.get("repo_id").as_str().map(String::from).unwrap_or_else(|| task.input.get("home_repo").js_string()), x.get("path").js_string()))
                    })
                    .collect::<Result<_>>()?,
                Value::Undefined | Value::Null => {
                    // default: every artifact registered so far
                    let mut v: Vec<(String, String)> = Vec::new();
                    for e in task.events.iter().filter(|e| e.get("type").is_str("artifact.registered")) {
                        let k = (e.get("data").get("repo_id").js_string(), e.get("data").get("path").js_string());
                        if !v.contains(&k) {
                            v.push(k);
                        }
                    }
                    v
                }
                _ => return usage("data.artifacts must be a list"),
            };
            let mut arts = Vec::new();
            for (rid, p) in wanted {
                let (rel, digest, _) = file_artifact(&loc, &rid, &p)?;
                arts.push(Value::Obj(Obj::new().with("repo_id", rid.as_str()).with("path", rel.as_str()).with("digest", Value::from(digest))));
            }
            let candidates = approval_candidates(&task, &loc)?;
            Value::Obj(
                Obj::new()
                    .with("decision", decision.as_str())
                    .with("by", by)
                    .with("note", d.get("note").or(Value::Null))
                    .with("artifacts", Value::Arr(arts))
                    .with("candidates", Value::Arr(candidates)),
            )
        }
        "delivery.updated" => {
            allow_keys(d, "data", &["repo_id", "status", "pr", "commit", "branch"])?;
            let rid = d.get("repo_id").js_string();
            if !repo_ids.contains(&rid) {
                return not_found(format!("repository {rid} is not part of this task ({})", repo_ids.join(", ")));
            }
            let st = d.get("status").js_string();
            if !["unchanged", "uncommitted", "committed", "pr_open", "merged", "closed", "unknown"].contains(&st.as_str()) {
                return usage("data.status must be unchanged, uncommitted, committed, pr_open, merged, closed or unknown");
            }
            Value::Obj(
                Obj::new()
                    .with("repo_id", rid.as_str())
                    .with("status", st.as_str())
                    .with("pr", d.get("pr").or(Value::Null))
                    .with("commit", d.get("commit").or(Value::Null))
                    .with("branch", d.get("branch").or(Value::Null)),
            )
        }
        "observation.recorded" => {
            allow_keys(d, "data", &["kind", "note", "repo_id"])?;
            let note = d.get("note").js_string();
            if note.is_empty() || note.chars().count() > 500 {
                return usage("data.note is required and at most 500 characters (no source code, output or conversation)");
            }
            Value::Obj(Obj::new().with("kind", d.get("kind").or(Value::Null)).with("repo_id", d.get("repo_id").or(Value::Null)).with("note", note))
        }
        "session.linked" => {
            allow_keys(d, "data", &["host"])?;
            let h = d.get("host");
            allow_keys(h, "data.host", &["name", "version", "session_id"])?;
            if !h.get("name").as_str().is_some_and(|s| !s.is_empty()) {
                return usage("data.host.name is required");
            }
            Value::Obj(Obj::new().with("host", h.clone()))
        }
        other => {
            return usage(format!(
                "type {other:?} cannot be recorded (approval.recorded, delivery.updated, observation.recorded, session.linked); SDD switches go through resume"
            ))
        }
    };
    let ev = store::append_event(&mut task, &run_id, &ty, &source, data)?;
    let mut warnings = Vec::new();
    let loc = locate(&task, &req.strings("paths")?)?;
    let hints = note_changed_policy(&mut task, &run_id, &loc, &mut warnings)?;
    Ok(Out { result: Value::Obj(Obj::new().with("event", ev).with("policy_hints", Value::Arr(hints))), warnings })
}
