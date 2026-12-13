#![allow(unused_imports)]
use super::*;
use crate::assets::Assets;
use crate::repo::HARNESS_DIR;
use crate::util::{io_err, mkdir_p, now_iso, read_text};
use crate::value::strict_eq;
use super::discover::{assets_event, normalize_sdd};

pub fn prepare(req: &Request) -> Result<Out> {
    prepare_with_overrides(req, None, None)
}

/// Internal entry point used by `nexum eval` to honour the pre-work `base_commit` and pinned
/// `engineering` commit captured by `nexum context` in the local session anchor.
pub fn prepare_with_overrides(req: &Request, base_commit_override: Option<&str>, engineering_override: Option<&Value>) -> Result<Out> {
    req.allow(&["task_id", "requirement", "home_repo", "repositories", "sdd", "planned_paths", "host"])?;
    let cwd = req.cwd();
    let mut warnings = Vec::new();
    // requirement
    let rq = req.get("requirement");
    allow_keys(rq, "requirement", &["title", "external_id", "summary"])?;
    let title = rq.get("title").as_str().map(js_trim).filter(|s| !s.is_empty()).ok_or_else(|| Error::Usage("requirement.title is required".into()))?.to_string();
    // repositories
    let mut entries: Vec<(Option<String>, String)> = Vec::new(); // (requested id, path)
    match req.get("repositories") {
        Value::Undefined | Value::Null => {}
        Value::Arr(a) => {
            for r in a {
                allow_keys(r, "repositories[]", &["path", "id"])?;
                let p = r.get("path").as_str().ok_or_else(|| Error::Usage("repositories[].path is required".into()))?;
                entries.push((r.get("id").as_str().map(String::from), resolve(&[&cwd, p])));
            }
        }
        _ => return usage("repositories must be a list"),
    }
    let home_req = req.str("home_repo");
    let mut states: Vec<(String, RepoState)> = Vec::new();
    for (rid, p) in &entries {
        let s = repo::observe(p)?.ok_or_else(|| Error::NotFound(format!("{p} is not a git repository")))?;
        if states.iter().any(|(_, x)| x.root == s.root) {
            continue;
        }
        let mut id = rid.clone().unwrap_or_else(|| repo::derive_id(&s));
        if !id.bytes().next().is_some_and(|c| c.is_ascii_lowercase() || c.is_ascii_digit())
            || id.len() > 64
            || !id.bytes().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, b'.' | b'_' | b'-'))
        {
            return usage(format!("invalid repository id {id:?} (lower-case letters, digits, . _ -)"));
        }
        let base = id.clone();
        let mut n = 2;
        while states.iter().any(|(x, _)| *x == id) {
            if rid.is_some() {
                return usage(format!("repository id {id} is used twice"));
            }
            id = format!("{base}-{n}");
            n += 1;
        }
        states.push((id, s));
    }
    // home repository
    let home_state: RepoState = match &home_req {
        Some(h) => {
            if let Some((_, s)) = states.iter().find(|(id, _)| id == h) {
                s.clone()
            } else {
                let p = resolve(&[&cwd, h]);
                let s = repo::observe(&p)?.ok_or_else(|| Error::NotFound(format!("home_repo {h} is neither a repository id nor a git repository path")))?;
                if !states.iter().any(|(_, x)| x.root == s.root) {
                    let id = repo::derive_id(&s);
                    let id = if states.iter().any(|(x, _)| *x == id) { format!("{id}-home") } else { id };
                    states.insert(0, (id, s.clone()));
                }
                s
            }
        }
        None => {
            if states.len() > 1 {
                return usage(format!(
                    "several repositories take part ({}); ask the user which one is the home repository (where the task record lives) and pass home_repo",
                    states.iter().map(|(id, _)| id.as_str()).collect::<Vec<_>>().join(", ")
                ));
            }
            if states.is_empty() {
                let s = repo::observe(&cwd)?.ok_or_else(|| Error::Usage(format!("{cwd} is not a git repository; pass repositories or home_repo")))?;
                states.push((repo::derive_id(&s), s.clone()));
                s
            } else {
                states[0].1.clone()
            }
        }
    };
    let home = home_state.root.clone();
    let home_id = states.iter().find(|(_, s)| s.root == home).map(|(id, _)| id.clone()).unwrap();
    // task identity
    let task_id = match req.str("task_id") {
        Some(t) => {
            if !store::valid_task_id(&t) {
                return usage(format!("invalid task_id {t:?}"));
            }
            t
        }
        None => crate::ids::uuid7(),
    };
    let dir = store::task_dir(&home, &task_id);
    if exists(&dir) {
        return Err(Error::Conflict(format!("task {task_id} already exists in {home}; use resume to continue it")));
    }
    // engineering assets (D5) and SDD
    let assets = match engineering_override {
        Some(eng) if eng.get("source").is_str("config") => {
            if let Ok(Some(tree)) = assets::tree_for_record(eng, &home) {
                Assets { engineering: eng.clone(), tree: Some(tree), offline: false }
            } else {
                assets::for_new_task(&home)?
            }
        }
        _ => assets::for_new_task(&home)?,
    };
    if assets.offline {
        warnings.push("could not reach the engineering source; using the cached copy".into());
    }
    let sdd_req = req.get("sdd");
    if sdd_req.is_nullish() {
        return usage("sdd is required: {source, name, selected_by[, reason]} (default: native host workflow or a team SDD)");
    }
    let sdd = normalize_sdd(sdd_req, &assets, &home, home_state.head.as_deref())?;
    let host = host_value(req)?;
    let planned = planned_paths(req, &states, &home_id)?;
    let policy = match &assets.tree {
        Some(t) => assets::read_policy(t)?,
        None => Value::Null,
    };
    let has_path_rules = policy.get("rules").as_arr().is_some_and(|a| !a.is_empty());
    if has_path_rules && planned.is_empty() {
        warnings.push(
            "the team Policy has path rules but no planned_paths were given: rules that need a decision before code changes cannot be shown now; pass the paths you expect to change".into(),
        );
    }
    let unregistered = assets::unregistered_checks(&policy);
    if !unregistered.is_empty() && policy.get("checks").as_arr().is_some_and(|a| !a.is_empty()) {
        warnings.push(format!("Policy rules require checks the registry does not define: {} (the agent chooses their commands)", unregistered.join(", ")));
    }
    // input.yaml
    let repos: Vec<Value> = states
        .iter()
        .map(|(id, s)| {
            let rel = relative(&home, &s.root);
            let is_abs_rel = rel.starts_with('/') || (rel.len() >= 2 && rel.as_bytes()[1] == b':');
            let path_val = if rel.is_empty() {
                Value::from(".")
            } else if is_abs_rel {
                Value::Null
            } else {
                Value::from(rel)
            };
            let recorded_base = if *id == home_id {
                base_commit_override
                    .filter(|b| !b.is_empty() && crate::util::git(&home, &["cat-file", "-e", &format!("{b}^{{commit}}")], true).ok().flatten().is_some())
                    .map(String::from)
                    .or_else(|| s.head.clone())
            } else {
                s.head.clone()
            };
            Value::Obj(
                Obj::new()
                    .with("id", id.as_str())
                    .with("remote", Value::from(s.remote.clone()))
                    .with("path", path_val)
                    .with("base_commit", Value::from(recorded_base))
                    .with("branch", Value::from(s.branch.clone())),
            )
        })
        .collect();
    let input = Value::Obj(
        Obj::new()
            .with("kind", store::TASK_KIND)
            .with("version", 1i64)
            .with("task_id", task_id.as_str())
            .with("created_at", now_iso())
            .with(
                "requirement",
                Value::Obj(
                    Obj::new()
                        .with("title", title.as_str())
                        .with("external_id", rq.get("external_id").or(Value::Null))
                        .with("summary", rq.get("summary").or(Value::Null)),
                ),
            )
            .with("home_repo", home_id.as_str())
            .with("repositories", Value::Arr(repos.clone()))
            .with("engineering", assets.engineering.clone())
            .with("sdd", sdd.clone()),
    );
    let _lock = store::lock_task(&home, &task_id)?;
    store::ensure_gitignore(&home)?;
    let input_text = crate::yaml::to_yaml(&input);
    store::write_atomic(&join(&[&dir, "input.yaml"]), &input_text)?;
    let mut task = store::open_task(&home, &task_id)?;
    let run_id = crate::ids::run_id();
    let run_repos: Vec<Value> = states
        .iter()
        .map(|(id, s)| Value::Obj(Obj::new().with("id", id.as_str()).with("head", Value::from(s.head.clone())).with("matched", true)))
        .collect();
    store::append_event(
        &mut task,
        &run_id,
        "run.started",
        "core",
        Value::Obj(
            Obj::new()
                .with("retry_of", Value::Null)
                .with("reason", "start")
                .with("host", host)
                .with("input_digest", sha256(input_text.as_bytes()))
                .with("engineering", assets.engineering.clone())
                .with("sdd", sdd.clone())
                .with("repositories", Value::Arr(run_repos)),
        ),
    )?;
    store::append_event(&mut task, &run_id, "assets.resolved", "core", assets_event(&assets.engineering, assets.tree.as_deref())?)?;
    let sdd_source = match sdd.get("selected_by").as_str() {
        Some("user") => "user",
        Some("harness") => "core",
        _ => "agent",
    };
    store::append_event(&mut task, &run_id, "sdd.selected", sdd_source, sdd.clone())?;
    let policy_hints = record_policy_matches(&mut task, &run_id, &policy, &planned, "planned")?;
    // index + hints
    let mut idx = assets::index(&assets.engineering, assets.tree.as_deref(), &sdd, &home)?;
    idx.set("policy_hints", Value::Arr(policy_hints))?;
    let loc_values: Vec<Value> = states
        .iter()
        .map(|(id, s)| {
            let rel = relative(&home, &s.root);
            repo_value(id, Some(s), Some(if rel.is_empty() { ".".into() } else { rel }), true)
        })
        .collect();
    let rel_dir = relative(&home, &dir);
    let mut result = Obj::new()
        .with("task_id", task_id.as_str())
        .with("run_id", run_id.as_str())
        .with("task_dir", rel_dir.as_str())
        .with("home_root", home.as_str())
        .with("artifacts_dir", format!("{rel_dir}/artifacts"))
        .with("input", input)
        .with("repositories", Value::Arr(loc_values))
        .with("assets", idx);
    result.set(
        "next",
        Value::from(
            "read baseline and policy_md, follow the SDD at assets.sdd.entry_path; register artifacts, verify, then finalize (all with cwd = home_root)",
        ),
    );
    Ok(Out { result: Value::Obj(result), warnings })
}

pub(super) fn planned_paths(req: &Request, states: &[(String, RepoState)], home_id: &str) -> Result<Vec<(String, Option<String>, String)>> {
    let mut out = Vec::new();
    match req.get("planned_paths") {
        Value::Undefined | Value::Null => {}
        Value::Arr(a) => {
            for p in a {
                allow_keys(p, "planned_paths[]", &["repo_id", "path"])?;
                let rid = p.get("repo_id").as_str().unwrap_or(home_id).to_string();
                let st = states
                    .iter()
                    .find(|(id, _)| *id == rid)
                    .ok_or_else(|| Error::NotFound(format!("planned_paths: repository {rid} is not part of this task")))?;
                out.push((rid, st.1.remote.clone(), p.get("path").js_string()));
            }
        }
        _ => return usage("planned_paths must be a list of {repo_id, path}"),
    }
    Ok(out)
}

// ---- record / register -------------------------------------------------------------------------

