//! Core commands of the v1 protocol. Each takes the parsed request and returns the `result`
//! object of the response envelope, plus warnings.

mod check;
mod convert;
mod discover;
mod finalize;
mod prepare;
mod record;
mod resume;
mod verify;

pub use check::check;
pub use convert::convert;
pub use discover::{discover, setup};
pub use finalize::{build_output, finalize};
pub use prepare::{prepare, prepare_with_overrides};
pub use record::{record, register};
pub use resume::resume;
pub use verify::verify;

use crate::assets;
use crate::error::{not_found, usage, Error, Result};
use crate::proto::{allow_keys, Request};
use crate::repo::{self, RepoState};
use crate::store::{self, Task};
use crate::util::{exists, find_repo_root, join, js_trim, read_bytes, relative, resolve, sha256, tool_id};
use crate::value::{Obj, Value};

pub struct Out {
    pub result: Value,
    pub warnings: Vec<String>,
}

fn out(result: Obj) -> Result<Out> {
    Ok(Out { result: Value::Obj(result), warnings: Vec::new() })
}

/// The git root of the request's cwd: the home repository of the tasks it addresses.
fn home_of(req: &Request) -> Result<String> {
    let cwd = req.cwd();
    if !exists(&cwd) {
        return not_found(format!("cwd {cwd} does not exist"));
    }
    match find_repo_root(&cwd)? {
        Some(r) => Ok(r),
        None => usage(format!("{cwd} is not inside a git repository; Nexum Spec records tasks in the home repository's .harness/")),
    }
}

fn task_id_of(req: &Request) -> Result<String> {
    req.str("task_id").ok_or_else(|| Error::Usage("task_id is required".into()))
}

fn repo_value(id: &str, s: Option<&RepoState>, path: Option<String>, matched: bool) -> Value {
    Value::Obj(
        Obj::new()
            .with("id", id)
            .with("path", Value::from(path))
            .with("root", Value::from(s.map(|x| x.root.clone())))
            .with("remote", Value::from(s.and_then(|x| x.remote.clone())))
            .with("head", Value::from(s.and_then(|x| x.head.clone())))
            .with("branch", Value::from(s.and_then(|x| x.branch.clone())))
            .with("dirty", s.map(|x| Value::Bool(x.dirty)).unwrap_or(Value::Null))
            .with("matched", matched),
    )
}

fn host_value(req: &Request) -> Result<Value> {
    let h = req.get("host");
    if h.is_nullish() {
        return Ok(Value::Null);
    }
    allow_keys(h, "host", &["name", "version", "session_id"])?;
    if !h.get("name").as_str().is_some_and(|s| !s.is_empty()) {
        return usage("host.name is required");
    }
    Ok(Value::Obj(
        Obj::new()
            .with("name", h.get("name").clone())
            .with("version", h.get("version").or(Value::Null))
            .with("session_id", h.get("session_id").or(Value::Null)),
    ))
}

// ---- located repositories ----------------------------------------------------------------------

pub struct Located {
    pub id: String,
    pub remote: Option<String>,
    pub state: Option<RepoState>,
    pub matched: bool,
    pub note: Option<String>,
}

/// Match the task's repositories to directories open on this machine: the home repository,
/// paths the host/agent passed, and the path hints recorded at prepare. Matching is by
/// credential-free remote; repositories without a remote match by recorded path only.
pub fn locate(task: &Task, paths: &[String]) -> Result<Vec<Located>> {
    let home_id = task.input.get("home_repo").js_string();
    let mut candidates: Vec<RepoState> = Vec::new();
    let add = |p: &str, c: &mut Vec<RepoState>| -> Result<()> {
        if let Some(s) = repo::observe(p)? {
            if !c.iter().any(|x| x.root == s.root) {
                c.push(s);
            }
        }
        Ok(())
    };
    let mut explicit_roots: Vec<String> = Vec::new();
    add(&task.home, &mut candidates)?;
    for p in paths {
        if let Some(s) = repo::observe(&resolve(&[p]))? {
            if !explicit_roots.contains(&s.root) {
                explicit_roots.push(s.root.clone());
            }
            if !candidates.iter().any(|x| x.root == s.root) {
                candidates.push(s);
            }
        }
    }
    let recorded = task.input.get("repositories").as_arr().cloned().unwrap_or_default();
    let mut known_hints: Vec<String> = vec![task.home.clone()];
    for r in &recorded {
        if let Some(h) = r.get("path").as_str() {
            let resolved = resolve(&[&task.home, h]);
            if !known_hints.contains(&resolved) {
                known_hints.push(resolved.clone());
            }
            add(&resolved, &mut candidates)?;
        }
    }
    let mut out = Vec::new();
    for r in &recorded {
        let id = r.get("id").js_string();
        let remote = r.get("remote").as_str().map(String::from);
        if id == home_id {
            let s = candidates.iter().find(|c| c.root == task.home).cloned();
            out.push(Located { id, remote, state: s, matched: true, note: None });
            continue;
        }
        let (state, matched, note) = match &remote {
            Some(rm) => {
                let key = repo::remote_key(rm);
                let hits: Vec<&RepoState> = candidates.iter().filter(|c| c.remote.as_deref().map(repo::remote_key).as_deref() == Some(key.as_str())).collect();
                match hits.len() {
                    0 => (None, false, Some(format!("no open directory has remote {rm}; open it in the host and pass its path"))),
                    1 => (Some(hits[0].clone()), true, None),
                    _ => (
                        None,
                        false,
                        Some(format!(
                            "several open directories have remote {rm}: {}; pass the one to use in paths",
                            hits.iter().map(|h| h.root.as_str()).collect::<Vec<_>>().join(", ")
                        )),
                    ),
                }
            }
            None => {
                let hint = r.get("path").as_str().map(|h| resolve(&[&task.home, h]));
                let by_hint = hint.and_then(|h| candidates.iter().find(|c| c.root == h && c.remote.is_none()).cloned());
                if let Some(s) = by_hint {
                    (Some(s), true, None)
                } else {
                    // Allow rebinding via explicitly passed no-remote paths not already tied to another recorded repo.
                    let rebind: Vec<&RepoState> = candidates
                        .iter()
                        .filter(|c| c.remote.is_none() && explicit_roots.contains(&c.root) && !known_hints.contains(&c.root))
                        .collect();
                    match rebind.len() {
                        1 => (Some(rebind[0].clone()), true, None),
                        0 => (None, false, Some("repository has no remote; pass its path to bind it again".into())),
                        _ => (
                            None,
                            false,
                            Some(format!(
                                "several open directories have no remote: {}; pass only the one for {id} in paths",
                                rebind.iter().map(|h| h.root.as_str()).collect::<Vec<_>>().join(", ")
                            )),
                        ),
                    }
                }
            }
        };
        out.push(Located { id, remote, state, matched, note });
    }
    Ok(out)
}

fn located_root<'a>(loc: &'a [Located], id: &str) -> Result<&'a str> {
    match loc.iter().find(|l| l.id == id) {
        None => not_found(format!("repository {id} is not part of this task")),
        Some(l) => match &l.state {
            Some(s) => Ok(&s.root),
            None => not_found(format!("repository {id} is not open here: {}", l.note.clone().unwrap_or_default())),
        },
    }
}

fn located_values(task: &Task, loc: &[Located]) -> Value {
    Value::Arr(
        loc.iter()
            .map(|l| {
                let path = l.state.as_ref().map(|s| relative(&task.home, &s.root)).map(|p| if p.is_empty() { ".".to_string() } else { p });
                let mut v = repo_value(&l.id, l.state.as_ref(), path, l.matched);
                if let (Some(n), Some(o)) = (&l.note, v.as_obj_mut()) {
                    o.set("note", Value::from(n.as_str()));
                }
                v
            })
            .collect(),
    )
}

// ---- version / digest --------------------------------------------------------------------------

pub fn version(req: &Request) -> Result<Out> {
    req.allow(&[])?;
    out(Obj::new().with("tool", "nexum-spec").with("version", assets::plugin_version()?).with("protocol", 1i64))
}

pub fn digest(req: &Request) -> Result<Out> {
    req.allow(&["kind", "path", "text"])?;
    let kind = req.str("kind").ok_or_else(|| Error::Usage("kind is required (file, spec_contract, plan)".into()))?;
    let path = req.str("path").map(|p| resolve(&[&req.cwd(), &p]));
    let bytes: Option<Vec<u8>> = match (&path, req.get("text")) {
        (Some(p), _) => {
            if exists(p) {
                Some(read_bytes(p)?)
            } else {
                None
            }
        }
        (None, Value::Str(t)) => Some(t.as_bytes().to_vec()),
        _ => return usage("path or text is required"),
    };
    let d = match (kind.as_str(), bytes) {
        (_, None) => Value::Null,
        ("file", Some(b)) => Value::from(sha256(&b)),
        ("spec_contract", Some(b)) => Value::from(crate::spec::contract_digest(&String::from_utf8_lossy(&b))),
        ("plan", Some(b)) => Value::from(crate::spec::plan_digest(&String::from_utf8_lossy(&b))),
        (k, _) => return usage(format!("unknown kind {k:?} (file, spec_contract, plan)")),
    };
    out(Obj::new().with("kind", kind.as_str()).with("digest", d))
}

// ---- setup -------------------------------------------------------------------------------------


fn open_for_write(req: &Request) -> Result<(String, String, store::Lock, Task)> {
    let home = home_of(req)?;
    let id = task_id_of(req)?;
    let _ = store::open_task(&home, &id)?; // format checks before locking
    let lock = store::lock_task(&home, &id)?;
    let task = store::open_task(&home, &id)?;
    Ok((home, id, lock, task))
}

/// The team Policy (`policy.yaml`) at the engineering commit the task recorded; `Null` when the
/// assets have none. `Err` when the assets or the file cannot be read.
fn task_policy(task: &Task) -> std::result::Result<Value, String> {
    match assets::tree_for_record(&task.engineering(), &task.home) {
        Ok(Some(tree)) => assets::read_policy(&tree).map_err(|e| e.message().to_string()),
        Ok(None) => Ok(Value::Null),
        Err(e) => Err(e.message().to_string()),
    }
}

/// At most this many matched paths are recorded per `policy.matched` event.
const MATCHED_PATHS_MAX: usize = 50;

/// Hints get a note when the selected SDD is not one the rule accepts.
fn with_sdd_note(mut hint: Value, sdd_name: &str) -> Value {
    if assets::sdd_mismatch(&hint, sdd_name) {
        let msg = format!("{}; the selected SDD {sdd_name} is not one of them", hint.get("message").js_string());
        if let Value::Obj(o) = &mut hint {
            o.set("message", Value::from(msg));
            o.set("sdd_mismatch", Value::from(true));
        }
    }
    hint
}

/// Append one `policy.matched` event per (rule, repository) the first time the rule matches,
/// from the planned paths (`trigger: planned`) or from the files actually changed
/// (`trigger: changed`). Returns the hints that are new. Never blocks (D3).
fn record_policy_matches(task: &mut Task, run_id: &str, policy: &Value, paths: &[(String, Option<String>, String)], trigger: &str) -> Result<Vec<Value>> {
    let sdd_name = task.sdd().get("name").js_string();
    let mut new = Vec::new();
    for h in assets::policy_hints(policy, paths) {
        let rule = h.get("rule").js_string();
        let rid = h.get("repo_id").js_string();
        let known = task.events.iter().any(|e| e.get("type").is_str("policy.matched") && e.get("data").get("rule").is_str(&rule) && e.get("data").get("repo_id").is_str(&rid));
        if known {
            continue;
        }
        let mut hit: Vec<Value> = h.get("paths").as_arr().cloned().unwrap_or_default();
        hit.truncate(MATCHED_PATHS_MAX);
        store::append_event(
            task,
            run_id,
            "policy.matched",
            "core",
            Value::Obj(
                Obj::new()
                    .with("rule", rule.as_str())
                    .with("repo_id", rid.as_str())
                    .with("trigger", trigger)
                    .with("paths", Value::Arr(hit))
                    .with("require", h.get("require").clone()),
            ),
        )?;
        new.push(with_sdd_note(h, &sdd_name));
    }
    Ok(new)
}

/// Policy rules that start to match the code as it changes (an agent may not know or report the
/// paths up front). Called by the writing commands after their own events.
fn note_changed_policy(task: &mut Task, run_id: &str, loc: &[Located], warnings: &mut Vec<String>) -> Result<Vec<Value>> {
    let Ok(policy) = task_policy(task) else { return Ok(Vec::new()) };
    if policy.is_nullish() {
        return Ok(Vec::new());
    }
    let mut changed = Vec::new();
    for l in loc {
        if let Some(s) = &l.state {
            for f in repo::changed_files(&s.root, base_commit(task, &l.id).as_deref())? {
                changed.push((l.id.clone(), l.remote.clone(), f));
            }
        }
    }
    let new = record_policy_matches(task, run_id, &policy, &changed, "changed")?;
    for h in &new {
        warnings.push(format!("new Policy match: {}", h.get("message").js_string()));
    }
    Ok(new)
}

fn base_commit(task: &Task, repo_id: &str) -> Option<String> {
    task.input.get("repositories").as_arr().and_then(|a| a.iter().find(|r| r.get("id").is_str(repo_id)).and_then(|r| r.get("base_commit").as_str().map(String::from)))
}

/// At most this many changed paths per repository are recorded with an approval.
const APPROVAL_PATHS_MAX: usize = 200;

/// What the code looked like when the user decided: per open repository, the content tree and
/// the files changed since the task's base commit (registered artifacts excluded). `check`
/// uses it to tell an approval given before code changes from one given after them.
fn approval_candidates(task: &Task, loc: &[Located]) -> Result<Vec<Value>> {
    let mut out = Vec::new();
    for l in loc {
        let Some(s) = &l.state else { continue };
        let artifacts: Vec<String> = task
            .events
            .iter()
            .filter(|e| e.get("type").is_str("artifact.registered") && e.get("data").get("repo_id").is_str(&l.id))
            .map(|e| e.get("data").get("path").js_string())
            .collect();
        let mut changed: Vec<String> = repo::changed_files(&s.root, base_commit(task, &l.id).as_deref())?.into_iter().filter(|f| !artifacts.contains(f)).collect();
        let truncated = changed.len() > APPROVAL_PATHS_MAX;
        changed.truncate(APPROVAL_PATHS_MAX);
        out.push(Value::Obj(
            Obj::new()
                .with("repo_id", l.id.as_str())
                .with("tree", Value::from(repo::content_tree(&s.root)))
                .with("changed_paths", Value::Arr(changed.into_iter().map(Value::from).collect()))
                .with("changed_paths_truncated", truncated),
        ));
    }
    Ok(out)
}

fn file_artifact(loc: &[Located], repo_id: &str, path: &str) -> Result<(String, Option<String>, Option<String>)> {
    let root = located_root(loc, repo_id)?.to_string();
    let rel = path.trim_start_matches("./").replace('\\', "/");
    if rel.is_empty() || rel.starts_with('/') || rel.split('/').any(|s| s == "..") {
        return usage(format!("artifact path {path:?} must be relative to the repository root"));
    }
    let abs = join(&[&root, &rel]);
    if !exists(&abs) {
        return Ok((rel, None, None));
    }
    if let (Ok(c_root), Ok(c_abs)) = (std::fs::canonicalize(&root), std::fs::canonicalize(&abs)) {
        if !c_abs.starts_with(&c_root) {
            return usage(format!("artifact path {path:?} points outside the repository root"));
        }
    }
    let digest = sha256(&read_bytes(&abs)?);
    let commit = if repo::committed_unchanged(&root, &rel)? { repo::head(&root)? } else { None };
    Ok((rel, Some(digest), commit))
}


#[allow(dead_code)]
pub fn tool() -> Result<String> {
    tool_id()
}
