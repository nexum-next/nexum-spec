//! Core commands of the v1 protocol. Each takes the parsed request and returns the `result`
//! object of the response envelope, plus warnings.

use std::io::Read;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use crate::assets::{self, Assets};
use crate::error::{not_found, usage, Error, Result};
use crate::proto::{allow_keys, Request};
use crate::repo::{self, RepoState, HARNESS_DIR};
use crate::store::{self, Task};
use crate::util::{exists, find_repo_root, io_err, join, js_trim, mkdir_p, now_iso, read_bytes, read_text, relative, resolve, sha256, tool_id};
use crate::value::{strict_eq, Obj, Value};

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

fn task_summaries(home: &str) -> Result<(Vec<Value>, Vec<Value>)> {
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
const THIRD_PARTY_SDDS: &[(&str, &str, &str)] = &[(
    "superpowers",
    "superpowers:brainstorming",
    "Claude Code: /plugin install superpowers@claude-plugins-official; Codex: /plugins, search superpowers, Install Plugin",
)];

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

fn normalize_sdd(v: &Value, assets: &Assets, home: &str, home_head: Option<&str>) -> Result<Value> {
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

fn assets_event(assets_eng: &Value, tree: Option<&str>) -> Result<Value> {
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

pub fn prepare(req: &Request) -> Result<Out> {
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
    let assets = assets::for_new_task(&home)?;
    if assets.offline {
        warnings.push("could not reach the engineering source; using the cached copy".into());
    }
    let sdd_req = req.get("sdd");
    if sdd_req.is_nullish() {
        return usage("sdd is required: {source, name, selected_by[, reason]} (default: Lite from the engineering source or the bundled Starter Pack)");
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
            Value::Obj(
                Obj::new()
                    .with("id", id.as_str())
                    .with("remote", Value::from(s.remote.clone()))
                    .with("path", path_val)
                    .with("base_commit", Value::from(s.head.clone()))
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

fn planned_paths(req: &Request, states: &[(String, RepoState)], home_id: &str) -> Result<Vec<(String, Option<String>, String)>> {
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

// ---- verify ------------------------------------------------------------------------------------

#[cfg(unix)]
fn signal_name(n: i32) -> String {
    match n {
        1 => "SIGHUP",
        2 => "SIGINT",
        3 => "SIGQUIT",
        6 => "SIGABRT",
        9 => "SIGKILL",
        11 => "SIGSEGV",
        13 => "SIGPIPE",
        14 => "SIGALRM",
        15 => "SIGTERM",
        _ => return format!("SIG{n}"),
    }
    .to_string()
}

struct RunOutput {
    code: Option<i32>,
    signal: Option<String>,
    output: Vec<u8>,
    spawned: bool,
}

fn run_shell(run: &str, dir: &str, timeout: Duration) -> RunOutput {
    let mut cmd = match std::env::var("SHELL") {
        Ok(s) if !s.is_empty() && !s.ends_with("fish") => {
            let mut c = Command::new(s);
            c.arg("-c").arg(run);
            c
        }
        _ if cfg!(windows) => {
            let mut c = Command::new("cmd");
            c.arg("/C").arg(run);
            c
        }
        _ => {
            let mut c = Command::new("sh");
            c.arg("-c").arg(run);
            c
        }
    };
    cmd.current_dir(dir).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    cmd.env("CI", std::env::var("CI").ok().filter(|v| !v.is_empty()).unwrap_or_else(|| "1".into())).env("FORCE_COLOR", "0");
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        unsafe {
            cmd.pre_exec(|| {
                libc::setpgid(0, 0);
                Ok(())
            });
        }
    }
    let mut child = match cmd.spawn() {
        Ok(c) => c,
        Err(_) => return RunOutput { code: None, signal: None, output: Vec::new(), spawned: false },
    };
    let mut so = child.stdout.take().unwrap();
    let mut se = child.stderr.take().unwrap();
    let t1 = std::thread::spawn(move || {
        let mut b = Vec::new();
        let _ = so.read_to_end(&mut b);
        b
    });
    let t2 = std::thread::spawn(move || {
        let mut b = Vec::new();
        let _ = se.read_to_end(&mut b);
        b
    });
    let started = Instant::now();
    let mut killed_at: Option<Instant> = None;
    let mut hard_killed = false;
    let status = loop {
        match child.try_wait() {
            Ok(Some(s)) => break Some(s),
            Ok(None) => {}
            Err(_) => break None,
        }
        if killed_at.is_none() && started.elapsed() >= timeout {
            killed_at = Some(Instant::now());
            #[cfg(unix)]
            unsafe {
                libc::kill(-(child.id() as i32), libc::SIGTERM);
            }
            #[cfg(not(unix))]
            {
                let _ = child.kill();
            }
        } else if !hard_killed && killed_at.is_some_and(|t| t.elapsed() >= Duration::from_secs(2)) {
            hard_killed = true;
            #[cfg(unix)]
            unsafe {
                libc::kill(-(child.id() as i32), libc::SIGKILL);
            }
            #[cfg(not(unix))]
            {
                let _ = child.kill();
            }
        }
        std::thread::sleep(Duration::from_millis(5));
    };
    let mut output = t1.join().unwrap_or_default();
    output.extend(t2.join().unwrap_or_default());
    let (code, signal) = match status {
        Some(s) => {
            #[cfg(unix)]
            {
                use std::os::unix::process::ExitStatusExt;
                (s.code(), s.signal().map(signal_name))
            }
            #[cfg(not(unix))]
            {
                if killed_at.is_some() {
                    (None, Some("SIGTERM".to_string()))
                } else {
                    (s.code(), None)
                }
            }
        }
        None => (None, None),
    };
    RunOutput { code, signal, output, spawned: true }
}

fn tail(bytes: &[u8], lines: usize) -> String {
    let s = String::from_utf8_lossy(bytes);
    let all: Vec<&str> = s.split('\n').collect();
    all[all.len().saturating_sub(lines)..].join("\n")
}

fn task_tree_ignore(task: &Task) -> Vec<String> {
    let Ok(policy) = task_policy(task) else {
        return Vec::new();
    };
    let matched: Vec<String> = task
        .events
        .iter()
        .filter(|e| e.get("type").is_str("policy.matched"))
        .map(|e| e.get("data").get("rule").js_string())
        .collect();
    if matched.is_empty() {
        return Vec::new();
    }
    assets::tree_ignore_for_rules(&policy, &matched)
}

pub fn verify(req: &Request) -> Result<Out> {
    req.allow(&["task_id", "run_id", "checks", "paths"])?;
    let (home, id, _lock, mut task) = open_for_write(req)?;
    let run_id = task.open_run(req.str("run_id").as_deref())?;
    let loc = locate(&task, &req.strings("paths")?)?;
    let checks = req.get("checks").as_arr().cloned().filter(|a| !a.is_empty()).ok_or_else(|| Error::Usage("checks must be a non-empty list".into()))?;
    let policy = task_policy(&task);
    let tree_ignore = task_tree_ignore(&task);
    // validate everything before running anything; a check given by id alone runs its portable
    // probe (`probes:`), central registry command (`checks:`), or repository command mapping
    // (`.harness/config.yaml` `checks:`).
    let mut resolved: Vec<(Value, Option<&'static str>, Option<Value>)> = Vec::new();
    for c in &checks {
        allow_keys(c, "checks[]", &["id", "repo_id", "command", "timeout_s", "ci", "manual", "agent"])?;
        let cid = c.get("id").as_str().filter(|s| !s.is_empty()).map(String::from).ok_or_else(|| Error::Usage("checks[].id is required".into()))?;
        let rid = c.get("repo_id").as_str().map(String::from).unwrap_or_else(|| task.input.get("home_repo").js_string());
        if !task.repo_ids().contains(&rid) {
            return not_found(format!("repository {rid} is not part of this task"));
        }
        let remote = loc.iter().find(|l| l.id == rid).and_then(|l| l.remote.clone());
        let probe = match &policy {
            Ok(p) => assets::registered_probe(p, &cid, &rid, remote.as_deref()),
            Err(_) => None,
        };
        let registered = match &policy {
            Ok(p) => assets::registered_check(p, &cid, &rid, remote.as_deref()).map_err(Error::Usage)?,
            Err(_) => None,
        };
        let repo_cmd = located_root(&loc, &rid).ok().and_then(|r| assets::repo_check_command(r, &cid));
        let n = ["command", "ci", "manual", "agent"].iter().filter(|k| !c.get(k).is_nullish()).count();
        let mut c = c.clone();
        let (source, run_probe) = match (n, &probe, &registered, &repo_cmd) {
            (0, Some(pr), _, _) => (Some("registry"), Some(pr.clone())),
            (0, None, Some(entry), _) => {
                if let Value::Obj(o) = &mut c {
                    o.set("command", entry.get("command").clone());
                }
                (Some("registry"), None)
            }
            (0, None, None, Some(cmd)) => {
                if let Value::Obj(o) = &mut c {
                    o.set("command", Value::from(cmd.as_str()));
                }
                (Some("registry"), None)
            }
            (0, None, None, None) => {
                let why = match &policy {
                    Err(e) => format!(" (the team Policy could not be read: {e})"),
                    Ok(_) => String::new(),
                };
                return usage(format!("check {cid}: the team Policy registers no command for it; give one of command, ci, manual, agent{why}"));
            }
            (1, _, _, _) if !c.get("command").is_nullish() => (Some("agent"), None),
            (1, _, _, _) => (None, None),
            _ => return usage(format!("check {cid}: give at most one of command, ci, manual, agent")),
        };
        if !c.get("command").is_nullish() || run_probe.is_some() {
            located_root(&loc, &rid)?;
        }
        resolved.push((c, source, run_probe));
    }
    let logs = join(&[&store::local_dir(&home), "logs", &id, &run_id]);
    let mut results = Vec::new();
    let mut events = Vec::new();
    for (c, command_source, probe_def) in &resolved {
        let cid = c.get("id").js_string();
        let rid = c.get("repo_id").as_str().map(String::from).unwrap_or_else(|| task.input.get("home_repo").js_string());
        let root = located_root(&loc, &rid).ok().map(String::from);
        let mut data = Obj::new().with("check_id", cid.as_str()).with("repo_id", rid.as_str());
        let mut shown = Obj::new().with("id", cid.as_str()).with("repo_id", rid.as_str());
        if let Some(pr) = probe_def {
            let root = root.clone().unwrap();
            let started = Instant::now();
            let (passed, out_text) = assets::run_probe(pr, &root)?;
            let duration = started.elapsed().as_millis() as i64;
            let result = if passed { "passed" } else { "failed" };
            let out_bytes = out_text.as_bytes();
            mkdir_p(&logs).map_err(|e| io_err(e, "mkdir", &logs))?;
            let safe: String = cid.chars().map(|ch| if ch.is_ascii_alphanumeric() || ch == '-' || ch == '_' { ch } else { '_' }).collect();
            let next_seq = task.events.iter().filter(|e| e.get("run_id").is_str(&run_id)).count() + 1;
            let log_path = join(&[&logs, &format!("{next_seq:04}-{safe}.log")]);
            std::fs::write(&log_path, out_bytes).map_err(|e| io_err(e, "write", &log_path))?;
            let cand = repo::candidate_ignoring(&root, &tree_ignore)?;
            let desc = format!("probe:{}:{}", pr.get("type").js_string(), pr.get("pattern").js_string());
            data.set("check_source", Value::from("program"));
            data.set("result", Value::from(result));
            data.set("exit_code", Value::from(if passed { 0i64 } else { 1i64 }));
            data.set("signal", Value::Null);
            data.set("duration_ms", Value::from(duration));
            data.set("command_digest", Value::from(sha256(desc.as_bytes())));
            data.set("command_source", Value::from("registry"));
            data.set("output_digest", Value::from(sha256(out_bytes)));
            data.set("candidate", cand);
            shown.set("command", Value::from(desc));
            shown.set("command_source", Value::from("registry"));
            shown.set("result", Value::from(result));
            shown.set("exit_code", Value::from(if passed { 0i64 } else { 1i64 }));
            shown.set("duration_ms", Value::from(duration));
            shown.set("log", Value::from(log_path));
            shown.set("output_tail", Value::from(tail(out_bytes, 30)));
        } else if let Value::Str(command) = c.get("command") {
            let root = root.clone().unwrap();
            let secs = c.get("timeout_s").as_num_or(1800.0);
            let started = Instant::now();
            let r = run_shell(command, &root, Duration::from_secs_f64(secs.max(1.0)));
            let duration = started.elapsed().as_millis() as i64;
            repo::clear_tree_cache();
            let result = if !r.spawned { "error" } else if r.code == Some(0) { "passed" } else { "failed" };
            mkdir_p(&logs).map_err(|e| io_err(e, "mkdir", &logs))?;
            let safe: String = cid.chars().map(|ch| if ch.is_ascii_alphanumeric() || ch == '-' || ch == '_' { ch } else { '_' }).collect();
            let next_seq = task.events.iter().filter(|e| e.get("run_id").is_str(&run_id)).count() + 1;
            let log_path = join(&[&logs, &format!("{next_seq:04}-{safe}.log")]);
            std::fs::write(&log_path, &r.output).map_err(|e| io_err(e, "write", &log_path))?;
            let cand = repo::candidate_ignoring(&root, &tree_ignore)?;
            data.set("check_source", Value::from("program"));
            data.set("result", Value::from(result));
            data.set("exit_code", Value::from(r.code.map(|x| x as i64)));
            data.set("signal", Value::from(r.signal.clone()));
            data.set("duration_ms", Value::from(duration));
            data.set("command_digest", Value::from(sha256(command.as_bytes())));
            data.set("command_source", Value::from(command_source.unwrap_or("agent")));
            data.set("output_digest", Value::from(sha256(&r.output)));
            data.set("candidate", cand);
            shown.set("command", Value::from(command.as_str()));
            shown.set("command_source", Value::from(command_source.unwrap_or("agent")));
            shown.set("result", Value::from(result));
            shown.set("exit_code", Value::from(r.code.map(|x| x as i64)));
            shown.set("duration_ms", Value::from(duration));
            shown.set("log", Value::from(log_path));
            shown.set("output_tail", Value::from(tail(&r.output, 30)));
        } else {
            let (kind, v) = ["ci", "manual", "agent"].iter().find(|k| !c.get(k).is_nullish()).map(|k| (*k, c.get(k).clone())).unwrap();
            let keys: &[&str] = match kind {
                "ci" => &["result", "url", "commit"],
                "manual" => &["result", "by", "note"],
                _ => &["result", "note"],
            };
            allow_keys(&v, &format!("checks[].{kind}"), keys)?;
            let result = v.get("result").js_string();
            if !["passed", "failed", "error", "not_run", "unknown"].contains(&result.as_str()) {
                return usage(format!("check {cid}: result must be passed, failed, error, not_run or unknown"));
            }
            if kind == "manual" && !v.get("by").as_str().is_some_and(|s| !s.is_empty()) {
                return usage(format!("check {cid}: manual.by is required"));
            }
            let mut cand = match &root {
                Some(r) => repo::candidate_ignoring(r, &tree_ignore)?,
                None => Value::Null,
            };
            // A CI result describes the commit CI built, not this working tree.
            if kind == "ci" {
                if let Value::Obj(o) = &mut cand {
                    match (root.as_deref(), v.get("commit").as_str()) {
                        (Some(r), Some(commit)) => match repo::commit_tree(r, commit) {
                            Some(t) => o.set("tree", Value::from(t)),
                            None => {
                                o.remove("tree");
                            }
                        },
                        _ => {
                            o.remove("tree");
                        }
                    }
                }
            }
            data.set("check_source", Value::from(if kind == "ci" { "ci" } else { kind }));
            data.set("result", Value::from(result.as_str()));
            data.set("candidate", cand);
            if kind == "ci" {
                data.set("evidence_url", v.get("url").or(Value::Null));
                data.set("commit", v.get("commit").or(Value::Null));
            }
            if kind == "manual" {
                data.set("by", v.get("by").clone());
            }
            data.set("note", v.get("note").or(Value::Null));
            shown.set("source", Value::from(kind));
            shown.set("result", Value::from(result.as_str()));
        }
        let src = match data.get("check_source").and_then(|x| x.as_str()) {
            Some("ci") => "ci",
            Some("manual") => "user",
            Some("agent") => "agent",
            _ => "core",
        };
        let ev = store::append_event(&mut task, &run_id, "verification.completed", src, Value::Obj(data))?;
        shown.set("evidence_ref", Value::from(store::evidence_ref(&ev)));
        events.push(ev);
        results.push(Value::Obj(shown));
    }
    let status = aggregate(results.iter().map(|r| r.get("result").js_string()).collect());
    let mut warnings = Vec::new();
    let hints = note_changed_policy(&mut task, &run_id, &loc, &mut warnings)?;
    Ok(Out {
        result: Value::Obj(
            Obj::new()
                .with("run_id", run_id.as_str())
                .with("status", status)
                .with("checks", Value::Arr(results))
                .with("events", Value::Arr(events))
                .with("policy_hints", Value::Arr(hints)),
        ),
        warnings,
    })
}

fn aggregate(results: Vec<String>) -> &'static str {
    if results.is_empty() {
        "not_run"
    } else if results.iter().all(|r| r == "passed") {
        "passed"
    } else if results.iter().any(|r| r == "failed" || r == "error") {
        "failed"
    } else {
        "partial"
    }
}

trait NumOr {
    fn as_num_or(&self, d: f64) -> f64;
}
impl NumOr for Value {
    fn as_num_or(&self, d: f64) -> f64 {
        match self {
            Value::Num(n) if n.is_finite() && *n > 0.0 => *n,
            _ => d,
        }
    }
}

// ---- resume ------------------------------------------------------------------------------------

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

// ---- finalize / output -------------------------------------------------------------------------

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
        let met = check_items.iter().all(|c| c.get("passed").truthy()) && !matches!(approval, Value::Bool(false)) && !matches!(sdd, Value::Bool(false));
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
fn without_policy(output: &Value) -> Value {
    let mut o = output.clone();
    if let Value::Obj(m) = &mut o {
        m.remove("policy");
    }
    o
}

/// The output as pre-release builds wrote it, before evidence state existed.
fn without_evidence_state(output: &Value) -> Value {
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
fn approval_artifacts(d: &Value) -> Vec<(String, String, Value)> {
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

fn finding(level: &str, code: &str, message: String) -> Value {
    Value::Obj(Obj::new().with("level", level).with("code", code).with("message", message))
}

fn check_task(task: &Task, paths: &[String]) -> Result<Vec<Value>> {
    let mut f = Vec::new();
    let inp = &task.input;
    for k in ["task_id", "created_at", "requirement", "home_repo", "repositories", "engineering", "sdd"] {
        if inp.get(k).is_undefined() {
            f.push(finding("error", "input.missing_field", format!("input.yaml has no {k}")));
        }
    }
    if !inp.get("task_id").is_str(&task.id) {
        f.push(finding("error", "input.task_id", format!("input.yaml task_id {} does not match the directory", inp.get("task_id").js_string())));
    }
    let runs = task.runs();
    if runs.is_empty() {
        f.push(finding("error", "runs.none", "the task has no Run events".into()));
        return Ok(f);
    }
    // event integrity
    let mut seen_ids: Vec<String> = Vec::new();
    for r in &runs {
        let evs: Vec<&Value> = task.events.iter().filter(|e| e.get("run_id").is_str(&r.run_id)).collect();
        for (i, e) in evs.iter().enumerate() {
            if e.get("seq").to_number() != (i + 1) as f64 {
                f.push(finding("error", "events.seq", format!("run {}: event {} has seq {}, expected {}", r.run_id, e.get("event_id").js_string(), e.get("seq").js_string(), i + 1)));
                break;
            }
        }
        if evs.first().map(|e| !e.get("type").is_str("run.started")).unwrap_or(true) {
            f.push(finding("error", "events.start", format!("run {} does not start with run.started", r.run_id)));
        }
    }
    for e in &task.events {
        let eid = e.get("event_id").js_string();
        if seen_ids.contains(&eid) {
            f.push(finding("error", "events.duplicate_id", format!("event id {eid} appears twice")));
        }
        seen_ids.push(eid);
        if !e.get("task_id").is_str(&task.id) {
            f.push(finding("error", "events.task_id", format!("event {} belongs to task {}", e.get("event_id").js_string(), e.get("task_id").js_string())));
        }
    }
    // detect orphan events/files whose run_id has no run.started
    let known_runs: Vec<&str> = runs.iter().map(|r| r.run_id.as_str()).collect();
    let mut orphan_runs: Vec<String> = Vec::new();
    for e in &task.events {
        let rid = e.get("run_id").js_string();
        if !known_runs.contains(&rid.as_str()) && !orphan_runs.contains(&rid) {
            orphan_runs.push(rid.clone());
            f.push(finding("error", "events.start", format!("run {rid} does not start with run.started")));
        }
    }
    let runs_dir = join(&[&task.dir, "runs"]);
    if exists(&runs_dir) {
        if let Ok(entries) = crate::util::read_dir(&runs_dir) {
            for e in entries.into_iter().filter(|e| !e.is_dir && e.name.ends_with(".jsonl")) {
                let stem = e.name.trim_end_matches(".jsonl");
                if !known_runs.contains(&stem) && !orphan_runs.iter().any(|r| r == stem) {
                    f.push(finding("error", "events.start", format!("runs/{} has no run.started event", e.name)));
                }
            }
        }
    }
    for r in &runs[..runs.len().saturating_sub(1)] {
        if r.finished.is_none() {
            f.push(finding("info", "runs.unfinished", format!("run {} ended without run.finished (status unknown); a later Run continued", r.run_id)));
        }
    }
    let last = runs.last().unwrap();
    if last.finished.is_none() {
        f.push(finding("warning", "runs.open", format!("run {} is still open; finalize it when the work stops", last.run_id)));
    }
    // output.yaml
    let out_path = join(&[&task.dir, "output.yaml"]);
    let output = build_output(task)?;
    let expected = crate::yaml::to_yaml(&output);
    if !exists(&out_path) {
        if last.finished.is_some() {
            f.push(finding("warning", "output.missing", "output.yaml is missing; run finalize with rebuild: true".into()));
        }
    } else {
        let actual = read_text(&out_path)?;
        if actual != expected {
            if actual == crate::yaml::to_yaml(&without_policy(&output)) || actual == crate::yaml::to_yaml(&without_evidence_state(&output)) {
                f.push(finding("info", "output.older_format", "output.yaml was generated by an earlier Core without evidence state or Policy obligations; run finalize with rebuild: true to add them".into()));
            } else {
                f.push(finding("warning", "output.stale", "output.yaml does not match the Run events; run finalize with rebuild: true (events win)".into()));
            }
        }
    }
    // artifacts that disappeared or changed
    let loc = locate(task, paths)?;
    for a in output.get("artifacts").as_arr().cloned().unwrap_or_default() {
        let rid = a.get("repo_id").js_string();
        if let Ok(root) = located_root(&loc, &rid) {
            let p = join(&[root, &a.get("path").js_string()]);
            if !exists(&p) {
                f.push(finding("warning", "artifact.missing", format!("artifact {}:{} no longer exists", rid, a.get("path").js_string())));
            } else if !a.get("digest").is_str(&sha256(&read_bytes(&p)?)) {
                f.push(finding("info", "artifact.changed", format!("artifact {}:{} changed since it was registered; register it again", rid, a.get("path").js_string())));
            }
        }
    }
    // evidence that no longer describes the artifacts or the code
    for a in output.get("approvals").as_arr().cloned().unwrap_or_default() {
        if !a.get("decision").is_str("approved") {
            continue;
        }
        let who = a.get("by").js_string();
        if a.get("state").is_str("artifacts_changed") {
            f.push(finding("warning", "approval.stale", format!("the approval by {who} ({}) predates later changes to the artifacts it covered; ask for a new decision", a.get("evidence_ref").js_string())));
        } else if a.get("state").is_str("current") {
            for art in a.get("artifacts").as_arr().cloned().unwrap_or_default() {
                let rid = art.get("repo_id").js_string();
                let Ok(root) = located_root(&loc, &rid) else { continue };
                let p = join(&[root, &art.get("path").js_string()]);
                let now = if exists(&p) { Value::from(sha256(&read_bytes(&p)?)) } else { Value::Null };
                if !strict_eq(&now, &art.get("digest").or(Value::Null)) {
                    f.push(finding("warning", "approval.stale", format!("{rid}:{} changed after the approval by {who}; ask for a new decision", art.get("path").js_string())));
                }
            }
        }
    }
    // Compare each check with the code as it is now, not only with later records: a change made
    // after the last Core call (or after finalize) leaves no event, but must not keep old evidence
    // current. check records nothing. Missing tree snapshots fail closed (verification.unverified_tree).
    let tree_ignore = task_tree_ignore(task);
    let live: Vec<(String, String)> =
        loc.iter().filter_map(|l| l.state.as_ref().and_then(|s| repo::content_tree_ignoring(&s.root, &tree_ignore)).map(|t| (l.id.clone(), t))).collect();
    let mut output = output;
    if let Some(Value::Arr(checks)) = output.as_obj_mut().and_then(|o| o.get_mut("verification")).and_then(|v| v.as_obj_mut()).and_then(|o| o.get_mut("checks")) {
        for c in checks.iter_mut() {
            if matches!(c.get("current"), Value::Bool(false)) {
                continue;
            }
            let (rid, cid) = (c.get("repo_id").js_string(), c.get("id").js_string());
            let Some((_, now)) = live.iter().find(|(id, _)| *id == rid) else { continue };
            let ran_on = task
                .events
                .iter()
                .rev()
                .find(|e| e.get("type").is_str("verification.completed") && e.get("data").get("repo_id").is_str(&rid) && e.get("data").get("check_id").is_str(&cid))
                .and_then(|e| e.get("data").get("candidate").get("tree").as_str().map(String::from));
            match ran_on {
                Some(ref t) if t == now => {
                    if let Some(o) = c.as_obj_mut() {
                        o.set("current", Value::Bool(true));
                    }
                }
                Some(_) => {
                    if let Some(o) = c.as_obj_mut() {
                        o.set("current", Value::Bool(false));
                        o.set("changed_since", Value::from("working tree"));
                    }
                }
                None => {
                    f.push(finding(
                        "warning",
                        "verification.unverified_tree",
                        format!("check {cid} in {rid} recorded no code tree snapshot; freshness cannot be verified"),
                    ));
                }
            }
        }
    }
    for c in output.get("verification").get("checks").as_arr().cloned().unwrap_or_default() {
        if matches!(c.get("current"), Value::Bool(false)) {
            let when = if c.get("changed_since").is_str("working tree") { "the code in the working tree differs from it" } else { "the code has changed since" };
            f.push(finding("warning", "verification.stale", format!("check {} in {} ran on other code ({when}); verify again", c.get("id").js_string(), c.get("repo_id").js_string())));
        }
    }
    let (active_waivers, expired_waivers) = assets::partition_waivers(&task.home);
    for w in &expired_waivers {
        f.push(finding(
            "warning",
            "waiver.expired",
            format!("waiver for {} expired on {} (approved by {})", w.get("id").js_string(), w.get("expires_at").js_string(), w.get("approved_by").js_string()),
        ));
    }
    let is_waived = |target: &str| active_waivers.iter().any(|w| w.get("id").is_str(target));
    for w in &active_waivers {
        f.push(finding(
            "info",
            "waiver.active",
            format!("waiver active for {} until {} (by {}: {})", w.get("id").js_string(), w.get("expires_at").js_string(), w.get("approved_by").js_string(), w.get("reason").js_string()),
        ));
    }
    // policy obligations (hints only, D3)
    let eng = task.engineering();
    match assets::tree_for_record(&eng, &task.home) {
        Ok(Some(tree)) => {
            let policy = assets::read_policy(&tree)?;
            let mut changed = Vec::new();
            for l in &loc {
                if let Some(s) = &l.state {
                    let base = inp.get("repositories").as_arr().and_then(|a| a.iter().find(|r| r.get("id").is_str(&l.id)).map(|r| r.get("base_commit").as_str().map(String::from))).flatten();
                    for file in repo::changed_files(&s.root, base.as_deref())? {
                        changed.push((l.id.clone(), l.remote.clone(), file));
                    }
                }
            }
            for h in assets::policy_hints(&policy, &changed) {
                f.push(finding("info", "policy.hint", h.get("message").js_string()));
                let hint_repo = h.get("repo_id").js_string();
                let rule = h.get("rule").js_string();
                let rule_waived = is_waived(&rule);
                let req = h.get("require");
                for c in req.get("checks").as_arr().cloned().unwrap_or_default() {
                    let cid = c.js_string();
                    if rule_waived || is_waived(&cid) {
                        continue;
                    }
                    let passed = output.get("verification").get("checks").as_arr().is_some_and(|a| {
                        a.iter().any(|x| {
                            x.get("id").is_str(&cid) && x.get("repo_id").is_str(&hint_repo) && x.get("result").is_str("passed") && matches!(x.get("current"), Value::Bool(true))
                        })
                    });
                    if !passed {
                        f.push(finding("warning", "policy.check_missing", format!("policy {rule} expects check {cid} in {hint_repo} to pass; no passing verification of the current code is recorded")));
                    }
                }
                if req.get("review").is_str("independent") && !rule_waived && !is_waived("independent-review") {
                    let reviewed = output.get("verification").get("checks").as_arr().is_some_and(|a| {
                        a.iter().any(|x| {
                            let id = x.get("id").js_string();
                            (id == "independent-review" || id.ends_with("-review"))
                                && x.get("repo_id").is_str(&hint_repo)
                                && x.get("result").is_str("passed")
                                && matches!(x.get("current"), Value::Bool(true))
                        })
                    });
                    if !reviewed {
                        f.push(finding(
                            "warning",
                            "policy.review_missing",
                            format!("policy {rule} expects an independent review in {hint_repo}; no passing review of the current code is recorded"),
                        ));
                    }
                }
                let has_approved = output
                    .get("approvals")
                    .as_arr()
                    .is_some_and(|a| a.iter().any(|x| x.get("decision").is_str("approved") && x.get("state").is_str("current")));
                if matches!(req.get("approval").as_str(), Some("before_code") | Some("before_merge")) && !has_approved && !rule_waived {
                    f.push(finding("warning", "policy.approval_missing", format!("policy {rule} expects an approval; no approval of the current artifacts is recorded (Harness enforces it in Hub)")));
                }
                if req.get("approval").is_str("before_code") && !rule_waived && approved_only_after_code(task, &policy, &loc, &hint_repo, &rule) {
                    f.push(finding("warning", "policy.approval_late", format!("policy {rule} expects an approval before code changes; every approval was recorded after files it covers in {hint_repo} had changed")));
                }
                let sdd_name = task.sdd().get("name").js_string();
                if assets::sdd_mismatch(&h, &sdd_name) && !rule_waived {
                    let accepted: Vec<String> = req.get("sdd").as_arr().cloned().unwrap_or_default().iter().map(|x| x.js_string()).collect();
                    f.push(finding("warning", "policy.sdd_mismatch", format!("policy {rule} expects SDD {}; the task uses {sdd_name}", accepted.join(" or "))));
                }
            }
            // checks run with another command than the one the team registered
            let mut latest: Vec<(String, String, &Value)> = Vec::new();
            for e in task.events.iter().filter(|e| e.get("type").is_str("verification.completed")) {
                let d = e.get("data");
                let k = (d.get("repo_id").js_string(), d.get("check_id").js_string());
                match latest.iter_mut().find(|(r, c, _)| *r == k.0 && *c == k.1) {
                    Some(slot) => slot.2 = d,
                    None => latest.push((k.0, k.1, d)),
                }
            }
            for (rid, cid, d) in latest {
                let Some(ran) = d.get("command_digest").as_str() else { continue };
                let remote = loc.iter().find(|l| l.id == rid).and_then(|l| l.remote.clone());
                if let Ok(Some(entry)) = assets::registered_check(&policy, &cid, &rid, remote.as_deref()) {
                    if sha256(entry.get("command").js_string().as_bytes()) != ran {
                        f.push(finding("info", "check.command_mismatch", format!("check {cid} in {rid} ran a command other than the one the team registered")));
                    }
                }
            }
        }
        Ok(None) => {}
        Err(e) => {
            f.push(finding("info", "policy.source_unavailable", format!("could not load engineering assets to evaluate policy.yaml: {}", e.message())));
        }
    }
    let ver = output.get("verification").get("status").js_string();
    if last.finished.as_ref().is_some_and(|x| x.get("data").get("status").is_str("finished")) && ver != "passed" {
        f.push(finding("info", "verification.status", format!("the task finished with verification status {ver}")));
    }
    Ok(f)
}

/// True when approvals exist that recorded what had changed, and every one of them was given
/// after files matching `rule` had already changed in `repo_id`. Approvals without that record
/// (older events) count as given in time.
fn approved_only_after_code(task: &Task, policy: &Value, loc: &[Located], repo_id: &str, rule: &str) -> bool {
    let remote = loc.iter().find(|l| l.id == repo_id).and_then(|l| l.remote.clone());
    let mut any = false;
    for e in task.events.iter().filter(|e| e.get("type").is_str("approval.recorded") && e.get("data").get("decision").is_str("approved")) {
        let Some(cands) = e.get("data").get("candidates").as_arr() else { return false };
        let Some(c) = cands.iter().find(|c| c.get("repo_id").is_str(repo_id)) else { return false };
        let paths: Vec<(String, Option<String>, String)> =
            c.get("changed_paths").as_arr().cloned().unwrap_or_default().iter().map(|p| (repo_id.to_string(), remote.clone(), p.js_string())).collect();
        if !assets::policy_hints(policy, &paths).iter().any(|h| h.get("rule").is_str(rule)) {
            return false;
        }
        any = true;
    }
    any
}

pub fn check(req: &Request) -> Result<Out> {
    req.allow(&["task_id", "paths"])?;
    let home = home_of(req)?;
    let paths = req.strings("paths")?;
    let mut tasks = Vec::new();
    let mut legacy = Vec::new();
    let mut invalid = Vec::new();
    let only = req.str("task_id");
    let (mut errors, mut warnings_n) = (0, 0);
    let entries = store::list_tasks(&home)?;
    if let Some(o) = &only {
        if !entries.iter().any(|e| &e.id == o) {
            return not_found(format!("no task {o} in {home}/.harness/tasks"));
        }
    }
    for t in entries.iter().filter(|e| only.as_ref().is_none_or(|o| o == &e.id)) {
        match &t.format {
            store::Format::Nexum(1) => {
                let findings = match store::open_task(&home, &t.id) {
                    Ok(task) => check_task(&task, &paths)?,
                    Err(e) => vec![finding("error", "task.unreadable", e.message().to_string())],
                };
                errors += findings.iter().filter(|x| x.get("level").is_str("error")).count();
                warnings_n += findings.iter().filter(|x| x.get("level").is_str("warning")).count();
                tasks.push(Value::Obj(Obj::new().with("task_id", t.id.as_str()).with("format", "nexum.task/1").with("findings", Value::Arr(findings))));
            }
            store::Format::Legacy => legacy.push(Value::Obj(Obj::new().with("task_id", t.id.as_str()).with("format", "harness.legacy").with("read_only", true))),
            store::Format::Nexum(v) => {
                errors += 1;
                invalid.push(Value::Obj(Obj::new().with("task_id", t.id.as_str()).with("reason", format!("unsupported input.yaml version {v}"))))
            }
            store::Format::Invalid(why) => {
                errors += 1;
                invalid.push(Value::Obj(Obj::new().with("task_id", t.id.as_str()).with("reason", why.as_str())))
            }
        }
    }
    let summary = Obj::new().with("errors", errors).with("warnings", warnings_n).with("tasks", tasks.len());
    out(Obj::new()
        .with("home_root", home.as_str())
        .with("tasks", Value::Arr(tasks))
        .with("legacy", Value::Arr(legacy))
        .with("invalid", Value::Arr(invalid))
        .with("summary", Value::Obj(summary))
        .with("note", "check reports only; it never blocks a merge (enforcement belongs to Nexum Coding Harness)"))
}

// ---- convert (.nexum 0.1.0 → .harness) ---------------------------------------------------------

pub fn convert(req: &Request) -> Result<Out> {
    req.allow(&["write"])?;
    let home = home_of(req)?;
    let src = join(&[&home, ".nexum", "tasks"]);
    let write = req.bool("write");
    let mut converted = Vec::new();
    let mut skipped = Vec::new();
    if !exists(&src) {
        return out(Obj::new().with("converted", Value::Arr(vec![])).with("skipped", Value::Arr(vec![])).with("written", write).with("note", "no .nexum/tasks in this repository"));
    }
    // already converted ids
    let mut done: Vec<(String, String)> = Vec::new();
    for t in store::list_tasks(&home)? {
        if let Ok(task) = store::open_task(&home, &t.id) {
            if let Some(from) = task.input.get("converted_from").get("id").as_str() {
                done.push((from.to_string(), t.id.clone()));
            }
        }
    }
    let state = repo::observe(&home)?.ok_or_else(|| Error::Usage(format!("{home} is not a git repository")))?;
    let home_id = repo::derive_id(&state);
    let mut names: Vec<String> = crate::util::read_dir(&src).map_err(|e| io_err(e, "scandir", &src))?.into_iter().filter(|e| e.is_dir).map(|e| e.name).collect();
    names.sort();
    for name in names {
        let old_dir = join(&[&src, &name]);
        let cpath = join(&[&old_dir, "contract.json"]);
        if !exists(&cpath) {
            skipped.push(Value::Obj(Obj::new().with("from", format!(".nexum/tasks/{name}")).with("reason", "no contract.json")));
            continue;
        }
        if let Some((_, tid)) = done.iter().find(|(f, _)| *f == name) {
            skipped.push(Value::Obj(Obj::new().with("from", format!(".nexum/tasks/{name}")).with("reason", format!("already converted to task {tid}"))));
            continue;
        }
        let c = match crate::util::read_json(&cpath) {
            Ok(c) => c,
            Err(e) => {
                skipped.push(Value::Obj(Obj::new().with("from", format!(".nexum/tasks/{name}")).with("reason", format!("contract.json: {}", e.message()))));
                continue;
            }
        };
        let task_id = crate::ids::uuid7();
        let dir = store::task_dir(&home, &task_id);
        let rel_dir = relative(&home, &dir);
        converted.push(Value::Obj(
            Obj::new()
                .with("from", format!(".nexum/tasks/{name}"))
                .with("task_id", task_id.as_str())
                .with("task_dir", rel_dir.as_str())
                .with("title", c.get("identity").get("title").clone())
                .with("status", c.get("lifecycle").get("status").clone()),
        ));
        if !write {
            continue;
        }
        let profile = c.get("profile").get("id").as_str().unwrap_or("lite").to_string();
        let created = c.get("identity").get("created_at").as_str().filter(|s| s.ends_with('Z')).map(String::from).unwrap_or_else(now_iso);
        let sdd = Value::Obj(
            Obj::new()
                .with("source", "third_party")
                .with("name", format!("nexum-spec-0.1-{profile}"))
                .with("entry", format!("nexum-spec@0.1.0 profile {profile}"))
                .with("version", "0.1.0")
                .with("selected_by", "convert")
                .with("reason", format!("converted from the 0.1.0 {profile} profile")),
        );
        let base = c.get("lifecycle").get("base_commit").as_str().map(String::from);
        let input = Value::Obj(
            Obj::new()
                .with("kind", store::TASK_KIND)
                .with("version", 1i64)
                .with("task_id", task_id.as_str())
                .with("created_at", created.as_str())
                .with(
                    "requirement",
                    Value::Obj(
                        Obj::new()
                            .with("title", c.get("identity").get("title").as_str().unwrap_or(&name).to_string())
                            .with("external_id", c.get("identity").get("source").get("ref").or(Value::Null))
                            .with("summary", Value::Null),
                    ),
                )
                .with("home_repo", home_id.as_str())
                .with(
                    "repositories",
                    Value::Arr(vec![Value::Obj(
                        Obj::new().with("id", home_id.as_str()).with("remote", Value::from(state.remote.clone())).with("path", ".").with("base_commit", Value::from(base.clone())).with("branch", Value::Null),
                    )]),
                )
                .with("engineering", assets::none().engineering)
                .with("sdd", sdd.clone())
                .with(
                    "converted_from",
                    Value::Obj(Obj::new().with("format", "nexum.task/v1 (.nexum, 0.1.0)").with("id", name.as_str()).with("path", format!(".nexum/tasks/{name}"))),
                ),
        );
        let _lock = store::lock_task(&home, &task_id)?;
        store::ensure_gitignore(&home)?;
        let input_text = crate::yaml::to_yaml(&input);
        store::write_atomic(&join(&[&dir, "input.yaml"]), &input_text)?;
        let mut task = store::open_task(&home, &task_id)?;
        let run_id = crate::ids::run_id();
        store::append_event(
            &mut task,
            &run_id,
            "run.started",
            "convert",
            Value::Obj(
                Obj::new()
                    .with("retry_of", Value::Null)
                    .with("reason", "convert")
                    .with("host", Value::Null)
                    .with("input_digest", sha256(input_text.as_bytes()))
                    .with("engineering", assets::none().engineering)
                    .with("sdd", sdd.clone())
                    .with("repositories", Value::Arr(vec![Value::Obj(Obj::new().with("id", home_id.as_str()).with("head", Value::from(state.head.clone())).with("matched", true))])),
            ),
        )?;
        store::append_event(
            &mut task,
            &run_id,
            "task.converted",
            "convert",
            Value::Obj(
                Obj::new()
                    .with("from", format!(".nexum/tasks/{name}"))
                    .with("status", c.get("lifecycle").get("status").clone())
                    .with("profile", profile.as_str())
                    .with("knobs", c.get("profile").get("knobs").clone())
                    .with("contract_digest", sha256(&read_bytes(&cpath)?)),
            ),
        )?;
        // copy spec/plan/review as artifacts
        let mut spec_rel = None;
        for f in ["spec.md", "plan.md", "review.md"] {
            let p = join(&[&old_dir, f]);
            if exists(&p) {
                let dest = join(&[&dir, "artifacts", f]);
                let bytes = read_bytes(&p)?;
                mkdir_p(&join(&[&dir, "artifacts"])).map_err(|e| io_err(e, "mkdir", &dir))?;
                std::fs::write(&dest, &bytes).map_err(|e| io_err(e, "write", &dest))?;
                let rel = relative(&home, &dest);
                if f == "spec.md" {
                    spec_rel = Some((rel.clone(), sha256(&bytes)));
                }
                store::append_event(
                    &mut task,
                    &run_id,
                    "artifact.registered",
                    "convert",
                    Value::Obj(
                        Obj::new()
                            .with("repo_id", home_id.as_str())
                            .with("path", rel.as_str())
                            .with("title", f)
                            .with("kind", f.trim_end_matches(".md"))
                            .with("digest", sha256(&bytes))
                            .with("commit", Value::Null),
                    ),
                )?;
            }
        }
        for rec in c.get("approval").get("records").as_arr().cloned().unwrap_or_default() {
            let arts = match &spec_rel {
                Some((p, _)) => vec![Value::Obj(Obj::new().with("repo_id", home_id.as_str()).with("path", p.as_str()).with("digest", Value::Null))],
                None => vec![],
            };
            let note = format!(
                "0.1.0 approval at {} (spec_digest {}){}",
                rec.get("at").js_string(),
                rec.get("spec_digest").js_string(),
                rec.get("note").as_str().map(|n| format!(": {n}")).unwrap_or_default()
            );
            store::append_event(
                &mut task,
                &run_id,
                "approval.recorded",
                "convert",
                Value::Obj(Obj::new().with("decision", "approved").with("by", rec.get("by").js_string()).with("note", note).with("artifacts", Value::Arr(arts))),
            )?;
        }
        let ev_path = join(&[&old_dir, "evidence.json"]);
        if exists(&ev_path) {
            if let Ok(ev) = crate::util::read_json(&ev_path) {
                if let Some(run) = ev.get("runs").as_arr().and_then(|r| r.first()).cloned() {
                    let cand = run.get("candidate");
                    let candidate = if cand.truthy() {
                        Value::Obj(Obj::new().with("head", cand.get("head").or(Value::Null)).with("dirty", cand.get("dirty").truthy()).with("worktree_digest", cand.get("worktree_digest").clone()))
                    } else {
                        Value::Null
                    };
                    for cmd in run.get("commands").as_arr().cloned().unwrap_or_default() {
                        let code = cmd.get("exit_code");
                        let result = if matches!(code, Value::Num(n) if *n == 0.0) { "passed" } else { "failed" };
                        store::append_event(
                            &mut task,
                            &run_id,
                            "verification.completed",
                            "convert",
                            Value::Obj(
                                Obj::new()
                                    .with("check_id", cmd.get("id").js_string())
                                    .with("repo_id", home_id.as_str())
                                    .with("check_source", "program")
                                    .with("result", result)
                                    .with("exit_code", code.or(Value::Null))
                                    .with("signal", cmd.get("signal").or(Value::Null))
                                    .with("duration_ms", cmd.get("duration_ms").or(Value::Null))
                                    .with("command_digest", sha256(cmd.get("run").js_string().as_bytes()))
                                    .with("output_digest", Value::Null)
                                    .with("candidate", candidate.clone()),
                            ),
                        )?;
                    }
                }
            }
        }
        let status = c.get("lifecycle").get("status").js_string();
        if status == "done" || status == "cancelled" {
            let st = if status == "done" { "finished" } else { "abandoned" };
            store::append_event(&mut task, &run_id, "run.finished", "convert", Value::Obj(Obj::new().with("status", st).with("note", Value::from(format!("0.1.0 status {status}")))))?;
            let output = build_output(&task)?;
            store::write_yaml(&join(&[&dir, "output.yaml"]), &output)?;
        }
    }
    let mut o = Obj::new().with("converted", Value::Arr(converted)).with("skipped", Value::Arr(skipped)).with("written", write);
    o.set(
        "note",
        Value::from(if write {
            "converted; review and commit .harness/tasks, then remove .nexum/ yourself (Core never deletes it)"
        } else {
            "dry run; call convert again with write: true after the user agrees"
        }),
    );
    out(o)
}

#[allow(dead_code)]
pub fn tool() -> Result<String> {
    tool_id()
}
