#![allow(unused_imports)]
use super::*;
use super::prepare::planned_paths;
use crate::assets::Assets;
use crate::repo::HARNESS_DIR;
use crate::util::{io_err, mkdir_p, now_iso, read_text};
use crate::value::strict_eq;

pub fn setup(req: &Request) -> Result<Out> {
    req.allow(&["engineering", "write"])?;
    let home = home_of(req)?;
    let cfg_path = join(&[&home, HARNESS_DIR, "config.yaml"]);
    let current = assets::read_config(&home)?;
    let mut changes = Vec::new();
    let mut warnings = Vec::new();
    let mut config = current.clone();
    let mut resolved = Value::Null;
    let eng = req.get("engineering");
    if !eng.is_undefined() {
        if matches!(eng, Value::Null) {
            if current.is_some() {
                config = Some(Value::Obj(Obj::new().with("version", 1i64)));
                changes.push(Value::Obj(Obj::new().with("file", ".harness/config.yaml").with("action", "remove-engineering")));
            }
        } else {
            allow_keys(eng, "engineering", &["repository", "ref"])?;
            let repository = eng.get("repository").as_str().filter(|s| !s.is_empty()).ok_or_else(|| Error::Usage("engineering.repository is required".into()))?.to_string();
            let rf = eng.get("ref").as_str().filter(|s| !s.is_empty()).map(String::from);
            let r = assets::resolve_source(&repository, rf.as_deref(), &home)?;
            if r.offline {
                warnings.push(format!("could not reach {repository}; using the cached copy"));
            }
            let sdds: Vec<Value> = assets::list_sdds(&r.tree).iter().map(|s| s.get("name").clone()).collect();
            resolved = Value::Obj(Obj::new().with("commit", r.commit.as_str()).with("sdd", Value::Arr(sdds)).with("has_policy_yaml", exists(&join(&[&r.tree, "policy.yaml"]))));
            let mut e = Obj::new().with("repository", repository.as_str());
            if let Some(x) = &rf {
                e.set("ref", Value::from(x.as_str()));
            }
            let new_cfg = Value::Obj(Obj::new().with("version", 1i64).with("engineering", Value::Obj(e)));
            let action = match &current {
                None => "create",
                Some(c) if crate::yaml::to_yaml(c) == crate::yaml::to_yaml(&new_cfg) => "keep",
                Some(_) => "update",
            };
            changes.push(Value::Obj(Obj::new().with("file", ".harness/config.yaml").with("action", action)));
            config = Some(new_cfg);
        }
    } else if current.is_none() {
        changes.push(Value::Obj(Obj::new().with("file", ".harness/config.yaml").with("action", "none (no shared engineering source; tasks use the bundled Starter Pack)")));
    } else {
        changes.push(Value::Obj(Obj::new().with("file", ".harness/config.yaml").with("action", "keep")));
    }
    let gi = join(&[&home, HARNESS_DIR, ".gitignore"]);
    let gi_ok = exists(&gi) && read_text(&gi)?.lines().any(|l| l.trim() == "/local/");
    changes.push(Value::Obj(Obj::new().with("file", ".harness/.gitignore").with("action", if gi_ok { "keep" } else { "append /local/" })));
    let write = req.bool("write");
    if write {
        if let Some(c) = &config {
            if changes.iter().any(|c| c.get("file").is_str(".harness/config.yaml") && !c.get("action").js_string().starts_with("keep") && !c.get("action").js_string().starts_with("none")) {
                store::write_yaml(&cfg_path, c)?;
            }
        }
        store::ensure_gitignore(&home)?;
    }
    let mut o = Obj::new()
        .with("root", home.as_str())
        .with("config_path", cfg_path.as_str())
        .with("config", Value::from(config))
        .with("resolved", resolved)
        .with("changes", Value::Arr(changes))
        .with("written", write)
        .with("starter_pack", assets::starter_pack_dir()?);
    if !write {
        o.set("next", Value::from("show the planned changes to the user; call setup again with write: true after they agree"));
    }
    Ok(Out { result: Value::Obj(o), warnings })
}

// ---- discover ----------------------------------------------------------------------------------

pub(super) fn task_summaries(home: &str) -> Result<(Vec<Value>, Vec<Value>)> {
    let mut tasks = Vec::new();
    let mut invalid = Vec::new();
    for t in store::list_tasks(home)? {
        match &t.format {
            store::Format::Nexum(1) => match store::open_task(home, &t.id) {
                Ok(task) => {
                    let runs = task.runs();
                    let last = runs.last();
                    tasks.push(Value::Obj(
                        Obj::new()
                            .with("task_id", t.id.as_str())
                            .with("format", "nexum.task/1")
                            .with("home_root", home)
                            .with("title", task.input.get("requirement").get("title").clone())
                            .with("external_id", task.input.get("requirement").get("external_id").or(Value::Null))
                            .with("runs", runs.len())
                            .with("last_run", Value::from(last.map(|r| r.run_id.clone())))
                            .with("last_run_status", Value::from(last.map(|r| r.status())))
                            .with("has_output", exists(&join(&[&task.dir, "output.yaml"]))),
                    ))
                }
                Err(e) => invalid.push(Value::Obj(Obj::new().with("task_id", t.id.as_str()).with("home_root", home).with("reason", e.message()))),
            },
            store::Format::Legacy => {
                let manifest = crate::util::read_json(&join(&[&t.dir, "manifest.json"])).unwrap_or(Value::Null);
                tasks.push(Value::Obj(
                    Obj::new()
                        .with("task_id", t.id.as_str())
                        .with("format", "harness.legacy")
                        .with("home_root", home)
                        .with("title", manifest.get("title").or(Value::Null))
                        .with("read_only", true),
                ))
            }
            store::Format::Nexum(v) => invalid.push(Value::Obj(Obj::new().with("task_id", t.id.as_str()).with("home_root", home).with("reason", format!("unsupported input.yaml version {v}")))),
            store::Format::Invalid(why) => invalid.push(Value::Obj(Obj::new().with("task_id", t.id.as_str()).with("home_root", home).with("reason", why.as_str()))),
        }
    }
    Ok((tasks, invalid))
}

pub fn discover(req: &Request) -> Result<Out> {
    req.allow(&["paths", "planned_paths"])?;
    let cwd = req.cwd();
    let mut paths = vec![cwd.clone()];
    for p in req.strings("paths")? {
        paths.push(resolve(&[&cwd, &p]));
    }
    let mut repos: Vec<RepoState> = Vec::new();
    let mut not_repos = Vec::new();
    for p in &paths {
        match repo::observe(p)? {
            Some(s) => {
                if !repos.iter().any(|r| r.root == s.root) {
                    repos.push(s)
                }
            }
            None => not_repos.push(Value::from(p.as_str())),
        }
    }
    let mut ids: Vec<String> = Vec::new();
    let mut repo_values = Vec::new();
    let mut tasks = Vec::new();
    let mut invalid = Vec::new();
    let mut warnings = Vec::new();
    let mut states: Vec<(String, RepoState)> = Vec::new();
    for s in &repos {
        let mut id = repo::derive_id(s);
        let base = id.clone();
        let mut n = 2;
        while ids.contains(&id) {
            id = format!("{base}-{n}");
            n += 1;
        }
        ids.push(id.clone());
        states.push((id.clone(), s.clone()));
        let mut v = repo_value(&id, Some(s), Some(s.root.clone()), true);
        if let Some(o) = v.as_obj_mut() {
            o.set("has_harness", Value::Bool(exists(&join(&[&s.root, HARNESS_DIR]))));
            o.set("has_config", Value::Bool(exists(&join(&[&s.root, HARNESS_DIR, "config.yaml"]))));
        }
        repo_values.push(v);
        let (t, i) = task_summaries(&s.root)?;
        tasks.extend(t);
        invalid.extend(i);
    }
    // SDD candidates from the first repository with .harness/config.yaml (preferring cwd's repo).
    let mut engineering = Value::Obj(Obj::new().with("configured", false));
    let mut sdd = Vec::new();
    let mut policy_tree: Option<String> = None;
    if let Some(cfg_repo) = repos.iter().find(|r| exists(&join(&[&r.root, HARNESS_DIR, "config.yaml"]))).or_else(|| repos.first()) {
        match assets::read_config(&cfg_repo.root) {
            Ok(Some(cfg)) if !cfg.get("engineering").is_nullish() => {
                let e = cfg.get("engineering");
                let repository = e.get("repository").js_string();
                let rf = e.get("ref").as_str().map(String::from);
                match assets::resolve_source(&repository, rf.as_deref(), &cfg_repo.root) {
                    Ok(r) => {
                        if r.offline {
                            warnings.push(format!("could not reach {repository}; using the cached copy"));
                        }
                        engineering = Value::Obj(
                            Obj::new().with("configured", true).with("repository", repository.as_str()).with("ref", Value::from(rf)).with("commit", r.commit.as_str()),
                        );
                        for s in assets::list_sdds(&r.tree) {
                            sdd.push(sdd_candidate("engineering", &s, &r.commit));
                        }
                        policy_tree = Some(r.tree.clone());
                    }
                    Err(e2) => {
                        engineering = Value::Obj(Obj::new().with("configured", true).with("repository", repository.as_str()).with("error", e2.message()));
                    }
                }
            }
            Ok(_) => {}
            Err(e) => warnings.push(e.message().to_string()),
        }
    }
    if !engineering.get("configured").truthy() {
        let b = assets::builtin()?;
        let v = b.engineering.get("version").js_string();
        for s in assets::list_sdds(b.tree.as_deref().unwrap_or("")) {
            sdd.push(sdd_candidate("builtin", &s, &v));
        }
        policy_tree = b.tree.clone();
    }
    // Policy rules that match the planned paths, before an SDD is chosen (never blocks, D3).
    let home_id = ids.first().cloned().unwrap_or_default();
    let planned = planned_paths(req, &states, &home_id)?;
    let policy = match &policy_tree {
        Some(t) => assets::read_policy(t)?,
        None => Value::Null,
    };
    let policy_hints = assets::policy_hints(&policy, &planned);
    if policy.get("rules").as_arr().is_some_and(|a| !a.is_empty()) && planned.is_empty() {
        warnings.push("the team Policy has path rules: pass planned_paths to see which apply before choosing an SDD".into());
    }
    let suggestion = sdd_suggestion(&policy_hints, &sdd);
    let mut o = Obj::new()
        .with("repositories", Value::Arr(repo_values))
        .with("engineering", engineering)
        .with("sdd", Value::Arr(sdd))
        .with("policy_hints", Value::Arr(policy_hints))
        .with("sdd_suggestion", suggestion)
        .with("tasks", Value::Arr(tasks))
        .with("invalid", Value::Arr(invalid));
    if !not_repos.is_empty() {
        o.set("not_repositories", Value::Arr(not_repos));
    }
    Ok(Out { result: Value::Obj(o), warnings })
}

/// Third-party methods a Policy may name although the engineering source does not ship them:
/// (name, host entry, how to install). They run from the host's own installation (never bundled).
const THIRD_PARTY_SDDS: &[(&str, &str, &str)] = &[
    (
        "native",
        "host:native",
        "Built-in host native agent workflow (Lite SDD; no plugin installation required)",
    ),
    (
        "superpowers",
        "superpowers:brainstorming",
        "Claude Code: /plugin install superpowers@claude-plugins-official; Codex: /plugins, search superpowers, Install Plugin",
    ),
];

/// The SDD the matched rules ask for: the first one every rule with `require.sdd` accepts, in the
/// order of the first such rule, that is a candidate or a known third-party method. `Null` when
/// no rule names an SDD; `{name: null}` with the reason when the rules disagree or nothing fits.
fn sdd_suggestion(hints: &[Value], candidates: &[Value]) -> Value {
    let lists: Vec<(String, Vec<String>)> = hints
        .iter()
        .filter_map(|h| {
            let a = h.get("require").get("sdd").as_arr().filter(|a| !a.is_empty())?;
            Some((h.get("rule").js_string(), a.iter().map(|x| x.js_string()).collect()))
        })
        .collect();
    if lists.is_empty() {
        return Value::Null;
    }
    let mut rules: Vec<String> = Vec::new();
    for (r, _) in &lists {
        if !rules.contains(r) {
            rules.push(r.clone());
        }
    }
    let accepted = |n: &String| lists.iter().all(|(_, l)| l.contains(n));
    let candidate = lists[0].1.iter().find(|n| accepted(n) && candidates.iter().any(|c| c.get("name").is_str(n)));
    let third = lists[0].1.iter().filter(|n| accepted(n)).find_map(|n| THIRD_PARTY_SDDS.iter().find(|(k, _, _)| k == n));
    let mut o = Obj::new().with("rules", Value::from(rules));
    match (candidate, third) {
        (Some(n), _) => o.set("name", Value::from(n.as_str())),
        (None, Some((name, entry, install))) => {
            o.set("name", Value::from(*name));
            o.set("source", Value::from("third_party"));
            o.set("entry", Value::from(*entry));
            o.set("install", Value::from(*install));
        }
        (None, None) => {
            o.set("name", Value::Null);
            o.set("reason", Value::from("no SDD candidate is accepted by every matched rule; ask the user"));
        }
    }
    Value::Obj(o)
}

fn sdd_candidate(source: &str, s: &Value, version: &str) -> Value {
    Value::Obj(
        Obj::new()
            .with("source", source)
            .with("name", s.get("name").clone())
            .with("entry", s.get("entry").clone())
            .with("description", s.get("description").clone())
            .with("version", version),
    )
}

// ---- prepare -----------------------------------------------------------------------------------

pub(super) fn normalize_sdd(v: &Value, assets: &Assets, home: &str, home_head: Option<&str>) -> Result<Value> {
    allow_keys(v, "sdd", &["source", "name", "entry", "version", "selected_by", "reason"])?;
    let source = v.get("source").as_str().unwrap_or("").to_string();
    let name = v.get("name").as_str().filter(|s| !s.is_empty()).ok_or_else(|| Error::Usage("sdd.name is required".into()))?.to_string();
    let selected_by = v.get("selected_by").as_str().unwrap_or("").to_string();
    if !["user", "agent", "harness"].contains(&selected_by.as_str()) {
        return usage("sdd.selected_by must be user, agent or harness");
    }
    let (entry, version) = match source.as_str() {
        "engineering" | "builtin" => {
            let want = if source == "engineering" { "config" } else { "builtin" };
            if !assets.engineering.get("source").is_str(want) {
                return usage(if source == "engineering" {
                    "sdd.source engineering needs a shared engineering source in .harness/config.yaml (or use builtin)".to_string()
                } else {
                    "sdd.source builtin is the bundled Starter Pack; this project has a shared engineering source, use source engineering".to_string()
                });
            }
            let entry = v.get("entry").as_str().map(String::from).unwrap_or_else(|| format!("sdd/{name}/SKILL.md"));
            let tree = assets.tree.as_deref().unwrap_or("");
            if entry.contains("..") || !exists(&join(&[tree, &entry])) {
                return not_found(format!("SDD entry {entry} does not exist in the engineering assets"));
            }
            let version = if source == "engineering" { assets.engineering.get("commit").js_string() } else { assets.engineering.get("version").js_string() };
            (entry, version)
        }
        "project" => {
            let entry = v.get("entry").as_str().filter(|s| !s.is_empty()).ok_or_else(|| Error::Usage("sdd.entry is required for project SDDs".into()))?.to_string();
            let p = join(&[home, &entry]);
            if entry.contains("..") || !exists(&p) {
                return not_found(format!("project SDD entry {entry} does not exist in the home repository"));
            }
            let version = match home_head {
                Some(h) if repo::committed_unchanged(home, &entry)? => h.to_string(),
                _ => sha256(&read_bytes(&p)?),
            };
            (entry, version)
        }
        "third_party" => {
            let entry = v.get("entry").as_str().filter(|s| !s.is_empty()).ok_or_else(|| Error::Usage("sdd.entry is required for third-party SDDs (the host entry, e.g. superpowers:brainstorming)".into()))?.to_string();
            let version = v.get("version").as_str().filter(|s| !s.is_empty()).unwrap_or("unknown").to_string();
            (entry, version)
        }
        _ => return usage("sdd.source must be engineering, builtin, project or third_party"),
    };
    Ok(Value::Obj(
        Obj::new()
            .with("source", source.as_str())
            .with("name", name.as_str())
            .with("entry", entry.as_str())
            .with("version", version.as_str())
            .with("selected_by", selected_by.as_str())
            .with("reason", v.get("reason").or(Value::Null)),
    ))
}

pub(super) fn assets_event(assets_eng: &Value, tree: Option<&str>) -> Result<Value> {
    let mut rules = Vec::new();
    let mut skills = Vec::new();
    let mut policy_digest = Value::Null;
    if let Some(t) = tree {
        let idx = assets::index(assets_eng, Some(t), &Value::Null, "")?;
        for r in idx.get("rules").as_arr().cloned().unwrap_or_default() {
            rules.push(Value::from(relative(t, &r.get("path").js_string())));
        }
        for s in idx.get("skills").as_arr().cloned().unwrap_or_default() {
            skills.push(s.get("name").clone());
        }
        let py = join(&[t, "policy.yaml"]);
        if exists(&py) {
            policy_digest = Value::from(sha256(&read_bytes(&py)?));
        }
    }
    Ok(Value::Obj(
        Obj::new().with("engineering", assets_eng.clone()).with("rules", Value::Arr(rules)).with("skills", Value::Arr(skills)).with("policy_digest", policy_digest),
    ))
}

