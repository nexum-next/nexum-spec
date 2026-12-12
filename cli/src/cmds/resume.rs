#![allow(unused_imports)]
use super::*;
use crate::assets::Assets;
use crate::repo::HARNESS_DIR;
use crate::util::{io_err, mkdir_p, now_iso, read_text};
use crate::value::strict_eq;
use super::discover::{assets_event, normalize_sdd, task_summaries};

fn pick_task(home: &str, req: &Request) -> Result<String> {
    if let Some(t) = req.str("task_id") {
        return Ok(t);
    }
    let (tasks, _) = task_summaries(home)?;
    let open: Vec<&Value> = tasks.iter().filter(|t| t.get("format").is_str("nexum.task/1") && !t.get("last_run_status").is_str("finished")).collect();
    match open.len() {
        1 => Ok(open[0].get("task_id").js_string()),
        0 => usage("no unfinished task in this repository; pass task_id"),
        _ => usage(format!(
            "several unfinished tasks: {}; pass task_id",
            open.iter().map(|t| format!("{} ({})", t.get("task_id").js_string(), t.get("title").js_string())).collect::<Vec<_>>().join(", ")
        )),
    }
}

pub fn resume(req: &Request) -> Result<Out> {
    req.allow(&["task_id", "paths", "host", "reason", "confirm", "sdd"])?;
    let home = home_of(req)?;
    let id = pick_task(&home, req)?;
    let _ = store::open_task(&home, &id)?;
    let _lock = store::lock_task(&home, &id)?;
    let mut task = store::open_task(&home, &id)?;
    let mut warnings = Vec::new();
    let confirm = req.get("confirm");
    if !confirm.is_nullish() {
        allow_keys(confirm, "confirm", &["engineering"])?;
    }
    let decision = confirm.get("engineering").as_str().map(String::from);
    if let Some(d) = &decision {
        if d != "keep" && d != "update" {
            return usage("confirm.engineering must be keep or update");
        }
    }
    // D8: the configured source and the recorded one must agree, and the recorded ref must still
    // resolve to the recorded commit; otherwise the user decides.
    let recorded = task.engineering();
    let mut engineering = recorded.clone();
    let mut source_event: Option<Value> = None;
    if recorded.get("source").is_str("config") {
        let cfg = assets::read_config(&home)?;
        let cfg_eng = cfg.as_ref().map(|c| c.get("engineering").clone()).unwrap_or(Value::Undefined);
        let rec_repo = recorded.get("repository").js_string();
        let rec_ref = recorded.get("ref").as_str().map(String::from);
        let rec_commit = recorded.get("commit").js_string();
        let cfg_repo = cfg_eng.get("repository").as_str().map(String::from);
        let (now_repo, now_ref) = match &cfg_repo {
            Some(r) => (r.clone(), cfg_eng.get("ref").as_str().map(String::from)),
            None => (rec_repo.clone(), rec_ref.clone()),
        };
        let repo_changed = cfg_repo.as_deref().is_some_and(|r| r != rec_repo);
        let ref_changed = cfg_repo.is_some() && now_ref != rec_ref;
        let resolved = assets::resolve_source(&now_repo, now_ref.as_deref(), &home);
        match resolved {
            Ok(r) => {
                if r.offline {
                    warnings.push(format!("could not reach {now_repo}; compared with the cached copy"));
                }
                if repo_changed || ref_changed || r.commit != rec_commit {
                    let details = Value::Obj(
                        Obj::new()
                            .with("recorded", recorded.clone())
                            .with(
                                "current",
                                Value::Obj(Obj::new().with("repository", now_repo.as_str()).with("ref", Value::from(now_ref.clone())).with("commit", r.commit.as_str())),
                            )
                            .with("repository_changed", repo_changed)
                            .with("ref_changed", ref_changed)
                            .with("options", Value::from(vec!["keep".to_string(), "update".to_string()])),
                    );
                    match decision.as_deref() {
                        None => {
                            let mut changes = Vec::new();
                            if repo_changed {
                                changes.push(format!("repository {rec_repo} -> {now_repo}"));
                            }
                            if ref_changed {
                                changes.push(format!(
                                    "ref {} -> {}",
                                    rec_ref.as_deref().unwrap_or("(default)"),
                                    now_ref.as_deref().unwrap_or("(default)")
                                ));
                            }
                            if r.commit != rec_commit {
                                changes.push(format!("commit {} -> {}", &rec_commit[..rec_commit.len().min(12)], &r.commit[..r.commit.len().min(12)]));
                            }
                            return Err(Error::Confirm(
                                format!(
                                    "the engineering source changed since this task recorded it ({}); ask the user: keep the recorded version, or update to {}",
                                    changes.join(", "),
                                    &r.commit[..r.commit.len().min(12)]
                                ),
                                details,
                            ));
                        }
                        Some("update") => {
                            engineering = Value::Obj(
                                Obj::new().with("source", "config").with("repository", now_repo.as_str()).with("ref", Value::from(now_ref)).with("commit", r.commit.as_str()),
                            );
                            source_event = Some(Value::Obj(Obj::new().with("decision", "update").with("from", recorded.clone()).with("to", engineering.clone())));
                        }
                        _ => {
                            source_event = Some(Value::Obj(Obj::new().with("decision", "keep").with("from", recorded.clone()).with("to", recorded.clone())));
                        }
                    }
                }
            }
            Err(e) => {
                // Unreachable source: continue on the recorded commit if it is cached.
                if assets::cached_tree(&rec_repo, &rec_commit, &home)?.is_some() && !repo_changed && !ref_changed {
                    warnings.push(format!("cannot check the engineering source ({}); continuing with the recorded commit from the cache", e.message()));
                } else {
                    return Err(e);
                }
            }
        }
    }
    let tree = assets::tree_for_record(&engineering, &home)?;
    // SDD switch opens the new Run with a new sdd.selected
    let mut sdd = task.sdd();
    let switch = !req.get("sdd").is_nullish();
    if switch {
        let a = Assets { engineering: engineering.clone(), tree: tree.clone(), offline: false };
        let home_head = repo::head(&home)?;
        sdd = normalize_sdd(req.get("sdd"), &a, &home, home_head.as_deref())?;
    } else if sdd.get("source").is_str("engineering") && engineering.get("commit").js_string() != recorded.get("commit").js_string() {
        let entry = sdd.get("entry").js_string();
        let t = tree.as_deref().unwrap_or("");
        if entry.contains("..") || !exists(&join(&[t, &entry])) {
            return not_found(format!(
                "SDD entry {entry} does not exist in the updated engineering assets; pass a new sdd in resume"
            ));
        }
    }
    let loc = locate(&task, &req.strings("paths")?)?;
    for l in &loc {
        if !l.matched {
            warnings.push(format!("repository {}: {}", l.id, l.note.clone().unwrap_or_default()));
        }
    }
    let runs = task.runs();
    let last = runs.last();
    let retry_of = last.map(|r| r.run_id.clone());
    let reason = match req.str("reason") {
        Some(r) if ["retry", "continue", "backfill"].contains(&r.as_str()) => r,
        Some(r) => return usage(format!("reason {r:?} must be retry, continue or backfill")),
        None => match last.map(|r| r.status()) {
            Some(s) if s == "finished" => "continue".into(),
            _ => "retry".into(),
        },
    };
    let host = host_value(req)?;
    let run_id = crate::ids::run_id();
    let input_digest = sha256(task.input_text.as_bytes());
    let run_repos: Vec<Value> = loc
        .iter()
        .map(|l| Value::Obj(Obj::new().with("id", l.id.as_str()).with("head", Value::from(l.state.as_ref().and_then(|s| s.head.clone()))).with("matched", l.matched)))
        .collect();
    store::append_event(
        &mut task,
        &run_id,
        "run.started",
        "core",
        Value::Obj(
            Obj::new()
                .with("retry_of", Value::from(retry_of.clone()))
                .with("reason", reason.as_str())
                .with("host", host)
                .with("input_digest", input_digest.as_str())
                .with("engineering", engineering.clone())
                .with("sdd", sdd.clone())
                .with("repositories", Value::Arr(run_repos)),
        ),
    )?;
    if let Some(se) = source_event {
        store::append_event(&mut task, &run_id, "source.confirmed", "user", se)?;
    }
    if engineering.get("commit").js_string() != recorded.get("commit").js_string() {
        store::append_event(&mut task, &run_id, "assets.resolved", "core", assets_event(&engineering, tree.as_deref())?)?;
    }
    if switch {
        let sdd_source = match sdd.get("selected_by").as_str() {
        Some("user") => "user",
        Some("harness") => "core",
        _ => "agent",
    };
    store::append_event(&mut task, &run_id, "sdd.selected", sdd_source, sdd.clone())?;
    }
    let mut idx = assets::index(&engineering, tree.as_deref(), &sdd, &home)?;
    if let Some(t) = &tree {
        let mut planned = Vec::new();
        for l in &loc {
            if let Some(s) = &l.state {
                let base = task.input.get("repositories").as_arr().and_then(|a| a.iter().find(|r| r.get("id").is_str(&l.id)).map(|r| r.get("base_commit").as_str().map(String::from))).flatten();
                for f in repo::changed_files(&s.root, base.as_deref())? {
                    planned.push((l.id.clone(), l.remote.clone(), f));
                }
            }
        }
        let policy = assets::read_policy(t)?;
        record_policy_matches(&mut task, &run_id, &policy, &planned, "changed")?;
        let sdd_name = sdd.get("name").js_string();
        let hints: Vec<Value> = assets::policy_hints(&policy, &planned).into_iter().map(|h| with_sdd_note(h, &sdd_name)).collect();
        idx.set("policy_hints", Value::Arr(hints))?;
    }
    let output = build_output(&task)?;
    let prev: Vec<Value> = runs
        .iter()
        .map(|r| {
            Value::Obj(
                Obj::new()
                    .with("run_id", r.run_id.as_str())
                    .with("status", r.status())
                    .with("reason", r.started.get("data").get("reason").clone())
                    .with("host", r.started.get("data").get("host").get("name").or(Value::Null))
                    .with("started_at", r.started.get("timestamp").clone()),
            )
        })
        .collect();
    let rel_dir = relative(&home, &task.dir);
    let result = Obj::new()
        .with("task_id", id.as_str())
        .with("run_id", run_id.as_str())
        .with("retry_of", Value::from(retry_of))
        .with("reason", reason.as_str())
        .with("task_dir", rel_dir.as_str())
        .with("home_root", home.as_str())
        .with("runs", Value::Arr(prev))
        .with("input", task.input.clone())
        .with("sdd", sdd)
        .with("repositories", located_values(&task, &loc))
        .with("assets", idx)
        .with("artifacts", output.get("artifacts").clone())
        .with("verification", output.get("verification").clone())
        .with("delivery", output.get("repositories").clone());
    Ok(Out { result: Value::Obj(result), warnings })
}
