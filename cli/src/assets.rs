//! Engineering assets: trusted project or user sources resolved to a full commit and
//! cached per commit (D5, D8), or the Starter Pack bundled with the plugin. Builds the asset index
//! (rules, skills, SDDs, policy) and Policy hints.

use std::process::{Command, Stdio};
use std::sync::Mutex;

use crate::error::{Error, Result};
use crate::repo::remote_key;
use crate::util::{basename, cwd, exists, glob_match, io_err, join, js_trim, mkdir_p, plugin_root, read_dir, read_text, resolve, rm_rf, sha256, tool_id};
use crate::value::{Obj, Value};
use crate::yaml::parse_yaml;

static CONFIG_OVERRIDE: Mutex<Option<String>> = Mutex::new(None);

pub fn set_config_override(path: Option<String>) {
    if let Ok(mut guard) = CONFIG_OVERRIDE.lock() {
        *guard = path;
    }
}

pub fn config_override() -> Option<String> {
    if let Ok(guard) = CONFIG_OVERRIDE.lock() {
        if let Some(ref p) = *guard {
            if !p.trim().is_empty() {
                return Some(p.clone());
            }
        }
    }
    std::env::var("NEXUM_SPEC_CONFIG")
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .map(|s| resolve(&[&cwd(), &s]))
}

fn preferred_cache_dir() -> String {
    if let Ok(d) = std::env::var("XDG_CACHE_HOME") {
        if !d.is_empty() {
            return join(&[&d, "nexum-spec"]);
        }
    }
    if cfg!(windows) {
        if let Ok(d) = std::env::var("LOCALAPPDATA") {
            return join(&[&d.replace('\\', "/"), "nexum-spec"]);
        }
    }
    let home = std::env::var("HOME").unwrap_or_else(|_| ".".into());
    join(&[&home, ".cache", "nexum-spec"])
}

fn dir_writable(dir: &str) -> bool {
    let probe_dir = join(&[dir, "locks"]);
    if mkdir_p(&probe_dir).is_err() {
        return false;
    }
    let probe = join(&[&probe_dir, &format!(".probe-{}", std::process::id())]);
    match std::fs::File::create(&probe) {
        Ok(_) => {
            let _ = std::fs::remove_file(&probe);
            true
        }
        Err(_) => false,
    }
}

/// Writable cache directory for engineering assets. Respects `NEXUM_SPEC_CACHE` verbatim;
/// otherwise prefers the user cache (`$XDG_CACHE_HOME/nexum-spec` or `~/.cache/nexum-spec`) and
/// falls back to the temp directory or `<home>/.harness/local/cache` when a sandbox blocks writes
/// to the user's home directory.
pub fn cache_dir_for(home: &str) -> String {
    if let Ok(d) = std::env::var("NEXUM_SPEC_CACHE") {
        if !d.is_empty() {
            return resolve(&[&d]);
        }
    }
    let preferred = preferred_cache_dir();
    if dir_writable(&preferred) {
        return preferred;
    }
    let tmp = std::env::temp_dir().to_string_lossy().replace('\\', "/");
    let tmp_cache = join(&[&tmp, "nexum-spec-cache"]);
    if dir_writable(&tmp_cache) {
        return tmp_cache;
    }
    #[cfg(unix)]
    {
        let uid = unsafe { libc::geteuid() };
        let fallback_tmp = format!("/tmp/nexum-spec-cache-{uid}");
        if dir_writable(&fallback_tmp) {
            return fallback_tmp;
        }
    }
    if !home.is_empty() {
        let _ = crate::store::ensure_gitignore(home);
        let local = join(&[home, ".harness", "local", "cache"]);
        if dir_writable(&local) {
            return local;
        }
    }
    preferred
}

pub fn starter_pack_dir() -> Result<String> {
    Ok(join(&[&plugin_root()?, "starter-pack"]))
}

fn is_local_path(s: &str) -> bool {
    s.starts_with('/') || s.starts_with("./") || s.starts_with("../") || s.starts_with("~/") || s.starts_with("file:")
        || (s.len() > 2 && s.as_bytes()[1] == b':' && (s.as_bytes()[2] == b'\\' || s.as_bytes()[2] == b'/'))
}

/// Where git should fetch from: local paths are resolved against the home repository.
pub fn fetch_location(repository: &str, home: &str) -> Result<String> {
    let repository = js_trim(repository);
    if repository.is_empty() || repository.starts_with('-') {
        return Err(Error::Usage(format!("invalid engineering repository {repository:?}")));
    }
    if !is_local_path(repository) {
        return Ok(repository.to_string());
    }
    let p = if let Some(rest) = repository.strip_prefix("file://") {
        // file:///C:/... on Windows -> C:/..., file:///path on Unix -> /path
        if cfg!(windows) && rest.starts_with('/') && rest.len() > 3 && rest.as_bytes()[2] == b':' {
            &rest[1..]
        } else {
            rest
        }
    } else {
        repository.strip_prefix("file:").unwrap_or(repository)
    };
    let p = match p.strip_prefix("~/") {
        Some(rest) => format!("{}/{rest}", std::env::var("HOME").unwrap_or_default()),
        None => p.to_string(),
    };
    Ok(resolve(&[home, &p]))
}

fn cache_lock(base: &str, key: &str) -> Result<crate::store::Lock> {
    let lock_path = join(&[base, "locks", &format!("{key}.lock")]);
    crate::store::acquire_lock(&lock_path, &format!("engineering cache {key}"))
}

fn git_in(dir: &str, args: &[&str], envs: &[(&str, &str)]) -> std::io::Result<std::process::Output> {
    let mut c = Command::new("git");
    c.args(args).current_dir(dir).stdin(Stdio::null());
    for (k, v) in envs {
        c.env(k, v);
    }
    c.output()
}

pub struct Resolved {
    pub commit: String,
    pub tree: String,
    pub offline: bool,
}

/// Resolve `ref` (branch, tag or commit; default branch when None) of a trusted source to a full
/// commit and make sure its tree is in the cache.
pub fn resolve_source(repository: &str, rf: Option<&str>, home: &str) -> Result<Resolved> {
    let location = fetch_location(repository, home)?;
    let key = &sha256(remote_key(&location).as_bytes())["sha256:".len()..][..16];
    let base = cache_dir_for(home);
    let _lock = cache_lock(&base, key)?;
    let repos = join(&[&base, "repos"]);
    mkdir_p(&repos).map_err(|e| io_err(e, "mkdir", &repos))?;
    let bare = join(&[&repos, &format!("{key}.git")]);
    let mut offline = false;
    if !exists(&join(&[&bare, "HEAD"])) {
        let _ = rm_rf(&bare);
        let o = git_in(&repos, &["clone", "--bare", "--quiet", "--", &location, &bare], &[])
            .map_err(|e| Error::Other(format!("cannot run git: {e}")))?;
        if !o.status.success() {
            return Err(Error::Other(format!(
                "cannot fetch engineering assets from {repository}: {}",
                js_trim(&String::from_utf8_lossy(&o.stderr))
            )));
        }
    } else {
        let o = git_in(
            &bare,
            &["fetch", "--quiet", "--force", "--prune", &location, "+refs/heads/*:refs/heads/*", "+refs/tags/*:refs/tags/*"],
            &[],
        );
        if !matches!(&o, Ok(x) if x.status.success()) {
            offline = true;
        }
        // keep HEAD pointing at the source's default branch (skip when offline)
        if !offline {
            if let Ok(o) = git_in(&bare, &["ls-remote", "--symref", "--", &location, "HEAD"], &[]) {
                let text = String::from_utf8_lossy(&o.stdout);
                if let Some(line) = text.lines().find(|l| l.starts_with("ref: ")) {
                    if let Some(r) = line[5..].split_whitespace().next() {
                        let _ = git_in(&bare, &["symbolic-ref", "HEAD", r], &[]);
                    }
                }
            }
        }
    }
    let want = match rf {
        Some(r) if !r.is_empty() => format!("{r}^{{commit}}"),
        _ => "HEAD^{commit}".to_string(),
    };
    let o = git_in(&bare, &["rev-parse", "--verify", "-q", &want], &[]).map_err(|e| Error::Other(format!("cannot run git: {e}")))?;
    let commit = js_trim(&String::from_utf8_lossy(&o.stdout)).to_string();
    if !o.status.success() || commit.is_empty() {
        return Err(Error::NotFound(format!(
            "ref {} not found in engineering source {repository}",
            rf.unwrap_or("(default branch)")
        )));
    }
    let tree = tree_for(&base, &bare, key, &commit)?;
    Ok(Resolved { commit, tree, offline })
}

/// The cached tree of a commit already fetched (no network). None when not cached.
pub fn cached_tree(repository: &str, commit: &str, home: &str) -> Result<Option<String>> {
    let location = fetch_location(repository, home)?;
    let key = &sha256(remote_key(&location).as_bytes())["sha256:".len()..][..16];
    let base = cache_dir_for(home);
    let dir = join(&[&base, "trees", key, commit]);
    if exists(&join(&[&dir, ".nexum-complete"])) {
        return Ok(Some(dir));
    }
    // Also check a read-only preferred user cache when running in a sandboxed fallback cache.
    if std::env::var("NEXUM_SPEC_CACHE").ok().filter(|s| !s.is_empty()).is_none() {
        let pref = join(&[&preferred_cache_dir(), "trees", key, commit]);
        if pref != dir && exists(&join(&[&pref, ".nexum-complete"])) {
            return Ok(Some(pref));
        }
    }
    let _lock = cache_lock(&base, key)?;
    if exists(&join(&[&dir, ".nexum-complete"])) {
        return Ok(Some(dir));
    }
    let bare = join(&[&base, "repos", &format!("{key}.git")]);
    if exists(&join(&[&bare, "HEAD"])) && git_in(&bare, &["cat-file", "-e", &format!("{commit}^{{commit}}")], &[]).map(|o| o.status.success()).unwrap_or(false) {
        return Ok(Some(tree_for(&base, &bare, key, commit)?));
    }
    Ok(None)
}

fn tree_for(base: &str, bare: &str, key: &str, commit: &str) -> Result<String> {
    let dir = join(&[base, "trees", key, commit]);
    if exists(&join(&[&dir, ".nexum-complete"])) {
        return Ok(dir);
    }
    let tmp = format!("{dir}.tmp-{}", std::process::id());
    let _ = rm_rf(&tmp);
    mkdir_p(&tmp).map_err(|e| io_err(e, "mkdir", &tmp))?;
    let index = format!("{tmp}.index");
    let o = git_in(bare, &["--work-tree", &tmp, "checkout", "-f", commit, "--", "."], &[("GIT_INDEX_FILE", &index)])
        .map_err(|e| Error::Other(format!("cannot run git: {e}")))?;
    let _ = std::fs::remove_file(&index);
    if !o.status.success() {
        let _ = rm_rf(&tmp);
        return Err(Error::Other(format!("cannot check out engineering assets {commit}: {}", js_trim(&String::from_utf8_lossy(&o.stderr)))));
    }
    std::fs::write(join(&[&tmp, ".nexum-complete"]), commit).map_err(|e| io_err(e, "write", &tmp))?;
    let _ = rm_rf(&dir);
    std::fs::rename(&tmp, &dir).map_err(|e| io_err(e, "rename", &dir))?;
    Ok(dir)
}

/// Digest of a directory tree (sorted relative paths and contents), used for the builtin pack.
pub fn tree_digest(dir: &str) -> Result<String> {
    fn walk(base: &str, d: &str, buf: &mut Vec<u8>) -> Result<()> {
        for e in read_dir(d).map_err(|e| io_err(e, "scandir", d))? {
            if e.name == ".git" || e.name == ".nexum-complete" {
                continue;
            }
            let p = join(&[d, &e.name]);
            if e.is_dir {
                walk(base, &p, buf)?;
            } else {
                buf.extend_from_slice(crate::util::relative(base, &p).as_bytes());
                buf.push(0);
                buf.extend_from_slice(&std::fs::read(&p).map_err(|e| io_err(e, "open", &p))?);
            }
        }
        Ok(())
    }
    let mut buf = Vec::new();
    walk(dir, dir, &mut buf)?;
    Ok(sha256(&buf))
}

pub fn plugin_version() -> Result<String> {
    Ok(tool_id()?.trim_start_matches("nexum-spec@").to_string())
}

/// The engineering reference of a task and the local tree to read it from.
pub struct Assets {
    pub engineering: Value,
    pub tree: Option<String>,
    pub offline: bool,
}

pub fn builtin() -> Result<Assets> {
    let dir = starter_pack_dir()?;
    let eng = Obj::new()
        .with("source", "builtin")
        .with("repository", Value::Null)
        .with("ref", Value::Null)
        .with("commit", Value::Null)
        .with("version", plugin_version()?)
        .with("digest", tree_digest(&dir)?);
    Ok(Assets { engineering: Value::Obj(eng), tree: Some(dir), offline: false })
}

pub fn none() -> Assets {
    let eng = Obj::new().with("source", "none").with("repository", Value::Null).with("ref", Value::Null).with("commit", Value::Null);
    Assets { engineering: Value::Obj(eng), tree: None, offline: false }
}

fn parse_config_file(p: &str) -> Result<Value> {
    let v = parse_yaml(&read_text(p)?).map_err(|e| Error::Usage(format!("{p}: {}", e.0)))?;
    if !matches!(v.get("version"), Value::Num(n) if *n == 1.0) {
        return Err(Error::Usage(format!("{p}: version must be 1")));
    }
    if let Some(o) = v.as_obj() {
        for k in o.keys() {
            if !["version", "engineering", "checks", "waivers"].contains(&k.as_str()) {
                return Err(Error::Usage(format!("{p}: unknown setting {k:?} (expected version, engineering, checks, waivers)")));
            }
        }
    }
    let eng = v.get("engineering");
    if !eng.is_nullish() && !eng.get("repository").as_str().is_some_and(|s| !s.is_empty()) {
        return Err(Error::Usage(format!("{p}: engineering.repository is required")));
    }
    let chks = v.get("checks");
    if !chks.is_nullish() {
        let map = chks.as_obj().ok_or_else(|| Error::Usage(format!("{p}: checks must be a mapping of check id to command")))?;
        for (cid, cmd) in map.iter() {
            if !is_check_id(cid) {
                return Err(Error::Usage(format!("{p}: checks.{cid:?} is not a valid check id")));
            }
            if !cmd.as_str().is_some_and(|s| !s.trim().is_empty()) {
                return Err(Error::Usage(format!("{p}: checks.{cid} must be a non-empty command string")));
            }
        }
    }
    let waivers = v.get("waivers");
    if !waivers.is_nullish() {
        let arr = waivers.as_arr().ok_or_else(|| Error::Usage(format!("{p}: waivers must be a list")))?;
        for (i, w) in arr.iter().enumerate() {
            let wo = w.as_obj().ok_or_else(|| Error::Usage(format!("{p}: waivers[{i}] must be a mapping")))?;
            for k in wo.keys() {
                if !["id", "reason", "approved_by", "expires_at"].contains(&k.as_str()) {
                    return Err(Error::Usage(format!("{p}: waivers[{i}]: unknown field {k:?}")));
                }
            }
            for req_k in ["id", "reason", "approved_by", "expires_at"] {
                if !w.get(req_k).as_str().is_some_and(|s| !s.trim().is_empty()) {
                    return Err(Error::Usage(format!("{p}: waivers[{i}].{req_k} is required")));
                }
            }
        }
    }
    Ok(v)
}

/// Merge a local gitignored managed projection (`.harness/local/managed-config.yaml`) over the
/// repository `.harness/config.yaml`. Checks are unioned (overlay fills/overrides matching ids),
/// engineering source follows the overlay when declared, and waivers follow the overlay when
/// explicitly specified (allowing empty `waivers: []` to suppress unmanaged local waivers).
fn merge_managed_overlay(repo_cfg: Value, overlay_cfg: Value) -> Value {
    let mut out = Obj::new().with("version", 1i64);
    let eng = if !overlay_cfg.get("engineering").is_nullish() {
        overlay_cfg.get("engineering").clone()
    } else {
        repo_cfg.get("engineering").clone()
    };
    if !eng.is_nullish() {
        out.set("engineering", eng);
    }
    let mut merged_checks = Obj::new();
    if let Some(rc) = repo_cfg.get("checks").as_obj() {
        for (k, v) in rc.iter() {
            merged_checks.set(k, v.clone());
        }
    }
    if let Some(oc) = overlay_cfg.get("checks").as_obj() {
        for (k, v) in oc.iter() {
            merged_checks.set(k, v.clone());
        }
    }
    if !merged_checks.is_empty() {
        out.set("checks", Value::Obj(merged_checks));
    }
    if overlay_cfg.as_obj().is_some_and(|o| o.contains("waivers")) {
        out.set("waivers", overlay_cfg.get("waivers").clone());
    } else if !repo_cfg.get("waivers").is_nullish() {
        out.set("waivers", repo_cfg.get("waivers").clone());
    }
    Value::Obj(out)
}

pub fn project_config(home: &str) -> Result<Option<Value>> {
    let path = join(&[home, ".harness", "config.yaml"]);
    exists(&path).then(|| parse_config_file(&path)).transpose()
}

pub fn read_config(home: &str) -> Result<Option<Value>> {
    if let Some(override_path) = config_override() {
        if !exists(&override_path) {
            return Err(Error::NotFound(format!("config file {override_path} does not exist")));
        }
        return Ok(Some(parse_config_file(&override_path)?));
    }
    let managed_path = join(&[home, ".harness", "local", "managed-config.yaml"]);
    let repo_cfg = project_config(home)?;
    let managed_cfg = if exists(&managed_path) { Some(parse_config_file(&managed_path)?) } else { None };
    match (repo_cfg, managed_cfg) {
        (Some(r), Some(m)) => Ok(Some(merge_managed_overlay(r, m))),
        (None, Some(m)) => Ok(Some(m)),
        (Some(r), None) => Ok(Some(r)),
        (None, None) => Ok(None),
    }
}

/// The explicit external config remains isolated. Otherwise only fill a missing
/// source; checks and waivers are always read from the existing config layers.
pub fn engineering_config(home: &str) -> Result<Option<Value>> {
    let cfg = read_config(home)?;
    if let Some(eng) = cfg.as_ref().map(|c| c.get("engineering")).filter(|e| !e.is_nullish()) {
        return Ok(Some(eng.clone()));
    }
    if config_override().is_some() {
        return Ok(None);
    }
    crate::profiles::for_repo(home)
}

/// Repository-local command mapping for an abstract check id (from `.harness/config.yaml`).
pub fn repo_check_command(home: &str, id: &str) -> Option<String> {
    let cfg = read_config(home).ok().flatten()?;
    cfg.get("checks").get(id).as_str().map(|s| s.trim().to_string()).filter(|s| !s.is_empty())
}

/// List all check ids configured in `.harness/config.yaml` `checks:`.
pub fn repo_check_ids(home: &str) -> Vec<String> {
    let Ok(Some(cfg)) = read_config(home) else {
        return Vec::new();
    };
    let Some(obj) = cfg.get("checks").as_obj() else {
        return Vec::new();
    };
    obj.iter()
        .filter(|(_, v)| v.as_str().is_some_and(|s| !s.trim().is_empty()))
        .map(|(k, _)| k.clone())
        .collect()
}

/// List portable probe ids in `policy.yaml` explicitly marked as baseline checks (`covers`
/// includes `"baseline"`) for this repository.
pub fn baseline_probe_ids(policy: &Value, repo_id: &str, remote: Option<&str>) -> Vec<String> {
    let Some(probes) = policy.get("probes").as_arr() else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for p in probes {
        if !check_applies(p, repo_id, remote) {
            continue;
        }
        let is_baseline = p.get("covers").as_arr().is_some_and(|a| a.iter().any(|x| x.is_str("baseline")));
        if is_baseline {
            let id = p.get("id").js_string();
            if !id.is_empty() && !out.contains(&id) {
                out.push(id);
            }
        }
    }
    out
}

/// Partition `.harness/config.yaml` waivers into `(active, expired)` relative to `now_iso()`.
pub fn partition_waivers(home: &str) -> (Vec<Value>, Vec<Value>) {
    let mut active = Vec::new();
    let mut expired = Vec::new();
    let Ok(Some(cfg)) = read_config(home) else {
        return (active, expired);
    };
    let now = crate::util::now_iso();
    let today = &now[..10.min(now.len())];
    for w in cfg.get("waivers").as_arr().cloned().unwrap_or_default() {
        let exp = w.get("expires_at").js_string();
        let is_active = if exp.len() == 10 { exp.as_str() >= today } else { exp.as_str() >= now.as_str() };
        if is_active {
            active.push(w);
        } else {
            expired.push(w);
        }
    }
    (active, expired)
}

/// Resolve the configured source for a new task (prepare), or the builtin pack without config.
pub fn for_new_task(home: &str) -> Result<Assets> {
    let Some(eng) = engineering_config(home)? else { return builtin() };
    let repository = eng.get("repository").js_string();
    let rf = eng.get("ref").as_str().map(String::from);
    let r = resolve_source(&repository, rf.as_deref(), home)?;
    let e = Obj::new()
        .with("source", "config")
        .with("repository", repository.as_str())
        .with("ref", Value::from(rf))
        .with("commit", r.commit.as_str());
    Ok(Assets { engineering: Value::Obj(e), tree: Some(r.tree), offline: r.offline })
}

/// The tree for a recorded engineering reference (resume): cached or fetched; builtin as is.
pub fn tree_for_record(eng: &Value, home: &str) -> Result<Option<String>> {
    match eng.get("source").as_str() {
        Some("builtin") => Ok(Some(starter_pack_dir()?)),
        Some("config") => {
            let repo = eng.get("repository").js_string();
            let commit = eng.get("commit").js_string();
            if let Some(t) = cached_tree(&repo, &commit, home)? {
                return Ok(Some(t));
            }
            let r = resolve_source(&repo, Some(&commit), home)?;
            Ok(Some(r.tree))
        }
        _ => Ok(None),
    }
}

// ---- index ----------------------------------------------------------------------------------------

pub fn frontmatter(text: &str) -> Value {
    let t = text.strip_prefix('\u{feff}').unwrap_or(text).replace("\r\n", "\n");
    if let Some(rest) = t.strip_prefix("---\n") {
        if let Some(end) = rest.find("\n---") {
            return parse_yaml(&rest[..end]).unwrap_or(Value::Null);
        }
    }
    Value::Null
}

fn first_heading(text: &str) -> Option<String> {
    text.lines().find_map(|l| l.strip_prefix("# ").map(|h| js_trim(h).to_string()))
}

fn walk_md(base: &str, d: &str, out: &mut Vec<String>) {
    if let Ok(entries) = read_dir(d) {
        for e in entries {
            let p = join(&[d, &e.name]);
            if e.is_dir {
                walk_md(base, &p, out);
            } else if e.name.ends_with(".md") && e.name.to_lowercase() != "readme.md" {
                out.push(crate::util::relative(base, &p));
            }
        }
    }
}

pub fn list_sdds(tree: &str) -> Vec<Value> {
    let mut out = Vec::new();
    let d = join(&[tree, "sdd"]);
    if let Ok(entries) = read_dir(&d) {
        for e in entries.into_iter().filter(|e| e.is_dir) {
            let skill = join(&[&d, &e.name, "SKILL.md"]);
            if !exists(&skill) {
                continue;
            }
            let fm = frontmatter(&read_text(&skill).unwrap_or_default());
            out.push(Value::Obj(
                Obj::new()
                    .with("name", e.name.as_str())
                    .with("entry", format!("sdd/{}/SKILL.md", e.name))
                    .with("description", fm.get("description").as_str().unwrap_or("").to_string()),
            ));
        }
    }
    out
}

pub fn read_policy(tree: &str) -> Result<Value> {
    let p = join(&[tree, "policy.yaml"]);
    if !exists(&p) {
        return Ok(Value::Null);
    }
    let v = parse_yaml(&read_text(&p)?).map_err(|e| Error::InvalidTask(format!("policy.yaml: {}", e.0)))?;
    validate_policy(&v)?;
    Ok(v)
}

fn validate_policy(v: &Value) -> Result<()> {
    let o = v.as_obj().ok_or_else(|| Error::InvalidTask("policy.yaml must be a YAML mapping".into()))?;
    for k in o.keys() {
        if !["kind", "version", "checks", "probes", "rules"].contains(&k.as_str()) {
            return Err(Error::InvalidTask(format!("policy.yaml: unknown field {k:?}")));
        }
    }
    if !v.get("kind").is_str("nexum.policy") {
        return Err(Error::InvalidTask("policy.yaml: kind must be \"nexum.policy\"".into()));
    }
    if !matches!(v.get("version"), Value::Num(n) if *n == 1.0) {
        return Err(Error::InvalidTask("policy.yaml: version must be 1".into()));
    }
    validate_checks(v)?;
    validate_probes(v)?;
    let rules = v.get("rules").as_arr().ok_or_else(|| Error::InvalidTask("policy.yaml: rules must be a list".into()))?;
    for (i, r) in rules.iter().enumerate() {
        let ro = r.as_obj().ok_or_else(|| Error::InvalidTask(format!("policy.yaml: rules[{i}] must be a mapping")))?;
        for k in ro.keys() {
            if !["id", "description", "when", "require", "reason"].contains(&k.as_str()) {
                return Err(Error::InvalidTask(format!("policy.yaml: rules[{i}]: unknown field {k:?}")));
            }
        }
        if !r.get("id").as_str().is_some_and(|s| !s.is_empty()) {
            return Err(Error::InvalidTask(format!("policy.yaml: rules[{i}].id is required")));
        }
        let when = r.get("when").as_obj().ok_or_else(|| Error::InvalidTask(format!("policy.yaml: rules[{i}].when is required")))?;
        for k in when.keys() {
            if !["paths", "keywords", "repositories"].contains(&k.as_str()) {
                return Err(Error::InvalidTask(format!("policy.yaml: rules[{i}].when: unknown field {k:?}")));
            }
        }
        let paths = r.get("when").get("paths").as_arr().filter(|a| !a.is_empty() && a.iter().all(|x| x.as_str().is_some()));
        if paths.is_none() {
            return Err(Error::InvalidTask(format!("policy.yaml: rules[{i}].when.paths must be a non-empty list of strings")));
        }
        for wkey in ["keywords", "repositories"] {
            let wv = r.get("when").get(wkey);
            if !wv.is_nullish() && !wv.as_arr().is_some_and(|a| a.iter().all(|x| x.as_str().is_some())) {
                return Err(Error::InvalidTask(format!("policy.yaml: rules[{i}].when.{wkey} must be a list of strings")));
            }
        }
        let req = r.get("require").as_obj().ok_or_else(|| Error::InvalidTask(format!("policy.yaml: rules[{i}].require is required")))?;
        for k in req.keys() {
            if !["approval", "sdd", "checks", "rules", "skills", "templates", "tree_ignore", "review"].contains(&k.as_str()) {
                return Err(Error::InvalidTask(format!("policy.yaml: rules[{i}].require: unknown field {k:?}")));
            }
        }
        let tpl = r.get("require").get("templates");
        if !tpl.is_nullish() {
            let Some(to) = tpl.as_obj() else {
                return Err(Error::InvalidTask(format!("policy.yaml: rules[{i}].require.templates must be a mapping of artifact -> template id")));
            };
            for (ak, tv) in to.iter() {
                if ak.trim().is_empty() || !tv.as_str().is_some_and(|s| !s.trim().is_empty()) {
                    return Err(Error::InvalidTask(format!("policy.yaml: rules[{i}].require.templates.{ak} must be a non-empty string")));
                }
            }
        }
        if let Some(ap) = r.get("require").get("approval").as_str() {
            if !["none", "before_code", "before_merge"].contains(&ap) {
                return Err(Error::InvalidTask(format!("policy.yaml: rules[{i}].require.approval must be none, before_code or before_merge")));
            }
        } else if !r.get("require").get("approval").is_nullish() {
            return Err(Error::InvalidTask(format!("policy.yaml: rules[{i}].require.approval must be a string")));
        }
        if let Some(rv) = r.get("require").get("review").as_str() {
            if !["self", "independent"].contains(&rv) {
                return Err(Error::InvalidTask(format!("policy.yaml: rules[{i}].require.review must be self or independent")));
            }
        } else if !r.get("require").get("review").is_nullish() {
            return Err(Error::InvalidTask(format!("policy.yaml: rules[{i}].require.review must be a string")));
        }
        for list_key in ["sdd", "checks", "rules", "skills", "tree_ignore"] {
            let lv = r.get("require").get(list_key);
            if !lv.is_nullish() && !lv.as_arr().is_some_and(|a| a.iter().all(|x| x.as_str().is_some())) {
                return Err(Error::InvalidTask(format!("policy.yaml: rules[{i}].require.{list_key} must be a list of strings")));
            }
        }
    }
    Ok(())
}

/// `probes:` — portable rule probes run natively by Core (regex_forbid / regex_require).
fn validate_probes(v: &Value) -> Result<()> {
    let p = v.get("probes");
    if p.is_nullish() {
        return Ok(());
    }
    let list = p.as_arr().ok_or_else(|| Error::InvalidTask("policy.yaml: probes must be a list".into()))?;
    let mut seen: Vec<String> = Vec::new();
    for (i, k) in list.iter().enumerate() {
        let ko = k.as_obj().ok_or_else(|| Error::InvalidTask(format!("policy.yaml: probes[{i}] must be a mapping")))?;
        for key in ko.keys() {
            if !["id", "description", "type", "scope", "pattern", "paths", "repositories", "covers"].contains(&key.as_str()) {
                return Err(Error::InvalidTask(format!("policy.yaml: probes[{i}]: unknown field {key:?}")));
            }
        }
        let id = k
            .get("id")
            .as_str()
            .filter(|s| is_check_id(s))
            .ok_or_else(|| Error::InvalidTask(format!("policy.yaml: probes[{i}].id must be lower-case letters, digits, '.', '_' or '-'")))?;
        if seen.iter().any(|s| s == id) {
            return Err(Error::InvalidTask(format!("policy.yaml: probe id {id:?} is defined twice")));
        }
        seen.push(id.to_string());
        let ty = k.get("type").as_str().unwrap_or("");
        if !["regex_forbid", "regex_require"].contains(&ty) {
            return Err(Error::InvalidTask(format!("policy.yaml: probes[{i}].type must be regex_forbid or regex_require")));
        }
        if let Some(sc) = k.get("scope").as_str() {
            if !["changed_lines", "changed_files", "all_files"].contains(&sc) {
                return Err(Error::InvalidTask(format!("policy.yaml: probes[{i}].scope must be changed_lines, changed_files or all_files")));
            }
        } else if !k.get("scope").is_nullish() {
            return Err(Error::InvalidTask(format!("policy.yaml: probes[{i}].scope must be a string")));
        }
        let pat = k.get("pattern").as_str().filter(|s| !s.is_empty()).ok_or_else(|| Error::InvalidTask(format!("policy.yaml: probes[{i}].pattern is required")))?;
        if let Err(e) = regex::Regex::new(pat) {
            return Err(Error::InvalidTask(format!("policy.yaml: probes[{i}].pattern invalid regex: {e}")));
        }
        if !k.get("paths").as_arr().is_some_and(|a| !a.is_empty() && a.iter().all(|x| x.as_str().is_some())) {
            return Err(Error::InvalidTask(format!("policy.yaml: probes[{i}].paths must be a non-empty list of strings")));
        }
        for list_key in ["repositories", "covers"] {
            let lv = k.get(list_key);
            if !lv.is_nullish() && !lv.as_arr().is_some_and(|a| a.iter().all(|x| x.as_str().is_some())) {
                return Err(Error::InvalidTask(format!("policy.yaml: probes[{i}].{list_key} must be a list of strings")));
            }
        }
    }
    Ok(())
}

/// The portable probe definition for check `id`, if the Policy defines one for this repository.
pub fn registered_probe(policy: &Value, id: &str, repo_id: &str, remote: Option<&str>) -> Option<Value> {
    let entry = policy.get("probes").as_arr()?.iter().find(|c| c.get("id").is_str(id))?.clone();
    check_applies(&entry, repo_id, remote).then_some(entry)
}

/// Extract added/modified `(rel_path, 1-based line_no, line_text)` from unified `git diff -U0`.
fn parse_diff_added_lines(diff: &str) -> Vec<(String, usize, String)> {
    let mut out = Vec::new();
    let mut current_file: Option<String> = None;
    let mut cur_line: usize = 0;
    for line in diff.lines() {
        if let Some(rest) = line.strip_prefix("+++ b/") {
            current_file = Some(rest.to_string());
            continue;
        }
        if line.starts_with("+++ /dev/null") {
            current_file = None;
            continue;
        }
        if line.starts_with("@@ ") {
            if let Some(plus_idx) = line.find(" +") {
                let after = &line[plus_idx + 2..];
                let num_str: String = after.chars().take_while(|c| c.is_ascii_digit()).collect();
                cur_line = num_str.parse::<usize>().unwrap_or(1);
            }
            continue;
        }
        if let Some(added) = line.strip_prefix('+') {
            if !line.starts_with("+++") {
                if let Some(f) = &current_file {
                    out.push((f.clone(), cur_line, added.to_string()));
                }
                cur_line = cur_line.saturating_add(1);
            }
        }
    }
    out
}

/// Run a portable probe (`regex_forbid` or `regex_require`) natively across repository files.
/// Supports `scope`: `changed_lines` (default for `regex_forbid` — zero legacy-debt false positives),
/// `changed_files` (default for `regex_require`), or `all_files`.
pub fn run_probe(probe: &Value, root: &str, base: Option<&str>) -> Result<(bool, String)> {
    let ty = probe.get("type").js_string();
    let pat = probe.get("pattern").js_string();
    let re = regex::Regex::new(&pat).map_err(|e| Error::InvalidTask(format!("probe regex error: {e}")))?;
    let globs: Vec<String> = probe.get("paths").as_arr().map(|a| a.iter().map(|x| x.js_string()).collect()).unwrap_or_default();
    let scope = probe
        .get("scope")
        .as_str()
        .unwrap_or(if ty == "regex_forbid" { "changed_lines" } else { "changed_files" });

    let mut hits: Vec<String> = Vec::new();
    let mut scanned_files = 0usize;
    let mut scanned_lines = 0usize;

    match scope {
        "changed_lines" => {
            let changed = crate::repo::changed_files(root, base)?;
            let matching_changed: Vec<String> = changed
                .into_iter()
                .filter(|f| !f.starts_with(".harness/") && globs.iter().any(|g| glob_match(g, f)))
                .collect();
            let untracked_raw = crate::util::git_out(root, &["ls-files", "--others", "--exclude-standard", "-z"])?;
            let untracked_set: std::collections::HashSet<String> = untracked_raw
                .split('\0')
                .filter(|s| !s.is_empty() && !s.starts_with(".harness/"))
                .map(String::from)
                .collect();

            // 1. Scan all lines of untracked matching files (brand-new files)
            let mut tracked_changed: Vec<String> = Vec::new();
            for rel in &matching_changed {
                scanned_files += 1;
                if untracked_set.contains(rel) {
                    let abs = join(&[root, rel]);
                    let Ok(text) = read_text(&abs) else { continue };
                    for (idx, line) in text.lines().enumerate() {
                        scanned_lines += 1;
                        if re.is_match(line) {
                            hits.push(format!("{rel}:{}: {}", idx + 1, line.trim()));
                        }
                    }
                } else {
                    tracked_changed.push(rel.clone());
                }
            }
            // 2. Scan only added/modified lines of tracked changed files via `git diff -U0`
            if !tracked_changed.is_empty() {
                let mut diff_args: Vec<String> = vec!["diff".into(), "-U0".into(), "--no-color".into()];
                let valid_base = match base {
                    Some(b) if crate::util::git(root, &["cat-file", "-e", &format!("{b}^{{commit}}")], true)?.is_some() => Some(b.to_string()),
                    _ => crate::repo::head(root)?,
                };
                if let Some(ref b) = valid_base {
                    diff_args.push(b.clone());
                } else {
                    diff_args.push("--cached".into());
                }
                diff_args.push("--".into());
                for f in &tracked_changed {
                    diff_args.push(f.clone());
                }
                let refs: Vec<&str> = diff_args.iter().map(String::as_str).collect();
                let diff_text = crate::util::git(root, &refs, true)?.unwrap_or_default();
                for (rel, line_no, line_text) in parse_diff_added_lines(&diff_text) {
                    if globs.iter().any(|g| glob_match(g, &rel)) {
                        scanned_lines += 1;
                        if re.is_match(&line_text) {
                            hits.push(format!("{rel}:{line_no}: {}", line_text.trim()));
                        }
                    }
                }
            }
        }
        "changed_files" => {
            let mut files: Vec<String> = crate::repo::changed_files(root, base)?
                .into_iter()
                .filter(|f| !f.starts_with(".harness/") && globs.iter().any(|g| glob_match(g, f)))
                .collect();
            files.sort();
            files.dedup();
            scanned_files = files.len();
            for rel in &files {
                let abs = join(&[root, rel]);
                let Ok(text) = read_text(&abs) else { continue };
                for (idx, line) in text.lines().enumerate() {
                    scanned_lines += 1;
                    if re.is_match(line) {
                        hits.push(format!("{rel}:{}: {}", idx + 1, line.trim()));
                    }
                }
            }
        }
        _ => {
            // "all_files": tracked + non-ignored untracked files via git ls-files.
            let out = crate::util::git_out(root, &["ls-files", "--cached", "--others", "--exclude-standard", "-z"])?;
            let mut files: Vec<String> = out
                .split('\0')
                .filter(|s| !s.is_empty() && !s.starts_with(".harness/"))
                .filter(|f| globs.iter().any(|g| glob_match(g, f)))
                .map(String::from)
                .collect();
            files.sort();
            files.dedup();
            scanned_files = files.len();
            for rel in &files {
                let abs = join(&[root, rel]);
                let Ok(text) = read_text(&abs) else { continue };
                for (idx, line) in text.lines().enumerate() {
                    scanned_lines += 1;
                    if re.is_match(line) {
                        hits.push(format!("{rel}:{}: {}", idx + 1, line.trim()));
                    }
                }
            }
        }
    }

    match ty.as_str() {
        "regex_forbid" => {
            if hits.is_empty() {
                Ok((true, format!("0 forbidden matches ({scope}: {scanned_lines} line(s) across {scanned_files} file(s))")))
            } else {
                Ok((false, hits.into_iter().take(20).collect::<Vec<_>>().join("\n")))
            }
        }
        "regex_require" => {
            if scanned_files == 0 && scope != "all_files" {
                Ok((true, format!("0 matching changed files ({scope})")))
            } else if !hits.is_empty() {
                Ok((true, format!("{} required match(es) ({scope}: {scanned_files} file(s))", hits.len())))
            } else {
                Ok((false, format!("required pattern `{pat}` not found ({scope}: {scanned_files} matching file(s))")))
            }
        }
        other => Err(Error::InvalidTask(format!("unknown probe type {other:?}"))),
    }
}

/// Extract L0 invariants from a rule file: frontmatter `invariants:` list, or fallback to up to
/// 4 top-level markdown bullets so existing rules work without edits.
pub fn rule_invariants(path: &str) -> Vec<String> {
    let Ok(text) = read_text(path) else {
        return Vec::new();
    };
    let fm = frontmatter(&text);
    if let Some(arr) = fm.get("invariants").as_arr() {
        let list: Vec<String> = arr.iter().filter_map(|v| v.as_str().map(|s| s.trim().to_string())).filter(|s| !s.is_empty()).collect();
        if !list.is_empty() {
            return list;
        }
    }
    let body = if let Some(rest) = text.strip_prefix("---\n") {
        rest.find("\n---").map(|i| &rest[i + 4..]).unwrap_or(&text)
    } else {
        &text
    };
    let mut out = Vec::new();
    let mut in_code = false;
    for line in body.lines() {
        let t = line.trim();
        if t.starts_with("```") {
            in_code = !in_code;
            continue;
        }
        if in_code {
            continue;
        }
        if let Some(item) = t.strip_prefix("- ").or_else(|| t.strip_prefix("* ")) {
            let item = item.trim();
            if !item.is_empty() {
                out.push(item.to_string());
                if out.len() >= 4 {
                    break;
                }
            }
        }
    }
    out
}

/// Rule id from frontmatter `id`, or relative path under `rules/` without `.md`.
pub fn rule_id_of(tree: &str, abs_path: &str) -> String {
    if let Ok(t) = read_text(abs_path) {
        if let Some(id) = frontmatter(&t).get("id").as_str().filter(|s| !s.trim().is_empty()) {
            return id.trim().to_string();
        }
    }
    let rules_root = join(&[tree, "rules"]);
    let rel = crate::util::relative(&rules_root, abs_path);
    rel.trim_end_matches(".md").to_string()
}

/// Superpowers version installed in the active host's plugin cache (Claude Code when
/// `CLAUDECODE` is set, otherwise Codex), or `None` when not installed.
pub fn detect_superpowers_version() -> Option<String> {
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

/// True when a rule or skill file explicitly declares `always: true` in its YAML frontmatter.
pub fn frontmatter_always(abs_path: &str) -> bool {
    let Ok(t) = read_text(abs_path) else {
        return false;
    };
    matches!(frontmatter(&t).get("always"), Value::Bool(true))
}

/// Match Policy rules against paths AND optional query keywords (for `nexum context` and
/// `nexum policy explain`).
pub fn policy_matches_context(policy: &Value, repo_id: &str, remote: Option<&str>, paths: &[String], query: Option<&str>) -> Vec<Value> {
    let mut out = Vec::new();
    let q_lower = query.map(|q| q.to_lowercase()).unwrap_or_default();
    let rk = remote.map(remote_key).unwrap_or_default();
    for r in policy.get("rules").as_arr().cloned().unwrap_or_default() {
        let repo_globs: Vec<String> = r.get("when").get("repositories").as_arr().map(|a| a.iter().map(|g| g.js_string()).collect()).unwrap_or_default();
        if !repo_globs.is_empty() && !repo_globs.iter().any(|g| glob_match(g, repo_id) || (!rk.is_empty() && glob_match(g, &rk))) {
            continue;
        }
        let path_globs: Vec<String> = r.get("when").get("paths").as_arr().map(|a| a.iter().map(|g| g.js_string()).collect()).unwrap_or_default();
        let matched_paths: Vec<String> = paths.iter().filter(|p| path_globs.iter().any(|g| glob_match(g, p))).cloned().collect();
        let kw_list: Vec<String> = r.get("when").get("keywords").as_arr().map(|a| a.iter().map(|k| k.js_string()).collect()).unwrap_or_default();
        let matched_kws: Vec<String> = if q_lower.is_empty() {
            Vec::new()
        } else {
            kw_list.into_iter().filter(|k| !k.is_empty() && q_lower.contains(&k.to_lowercase())).collect()
        };
        if matched_paths.is_empty() && matched_kws.is_empty() {
            continue;
        }
        out.push(Value::Obj(
            Obj::new()
                .with("rule", r.get("id").js_string())
                .with("description", r.get("description").or(Value::Null))
                .with("reason", r.get("reason").or(Value::Null))
                .with("matched_paths", Value::from(matched_paths))
                .with("matched_keywords", Value::from(matched_kws))
                .with("require", r.get("require").or(Value::Obj(Obj::new()))),
        ));
    }
    out
}

/// Collect deduplicated `require.tree_ignore` globs across matched policy rules/hints.
pub fn tree_ignore_for_rules(policy: &Value, matched_rule_ids: &[String]) -> Vec<String> {
    let mut out = Vec::new();
    for r in policy.get("rules").as_arr().cloned().unwrap_or_default() {
        let id = r.get("id").js_string();
        if !matched_rule_ids.is_empty() && !matched_rule_ids.contains(&id) {
            continue;
        }
        for g in r.get("require").get("tree_ignore").as_arr().cloned().unwrap_or_default() {
            let s = g.js_string();
            if !s.is_empty() && !out.contains(&s) {
                out.push(s);
            }
        }
    }
    out
}

fn is_check_id(s: &str) -> bool {
    let b = s.as_bytes();
    !b.is_empty() && b.len() <= 64 && b[0].is_ascii_alphanumeric() && b.iter().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || b"._-".contains(c))
}

/// `checks:` — the team's check registry: what a check id runs, and where.
fn validate_checks(v: &Value) -> Result<()> {
    let c = v.get("checks");
    if c.is_nullish() {
        return Ok(());
    }
    let list = c.as_arr().ok_or_else(|| Error::InvalidTask("policy.yaml: checks must be a list".into()))?;
    let mut seen: Vec<String> = Vec::new();
    for (i, k) in list.iter().enumerate() {
        let ko = k.as_obj().ok_or_else(|| Error::InvalidTask(format!("policy.yaml: checks[{i}] must be a mapping")))?;
        for key in ko.keys() {
            if !["id", "description", "command", "repositories", "covers"].contains(&key.as_str()) {
                return Err(Error::InvalidTask(format!("policy.yaml: checks[{i}]: unknown field {key:?}")));
            }
        }
        let id = k
            .get("id")
            .as_str()
            .filter(|s| is_check_id(s))
            .ok_or_else(|| Error::InvalidTask(format!("policy.yaml: checks[{i}].id must be lower-case letters, digits, '.', '_' or '-'")))?;
        if seen.iter().any(|s| s == id) {
            return Err(Error::InvalidTask(format!("policy.yaml: check id {id:?} is defined twice")));
        }
        seen.push(id.to_string());
        if !k.get("command").as_str().is_some_and(|s| !s.trim().is_empty()) {
            return Err(Error::InvalidTask(format!("policy.yaml: checks[{i}].command is required")));
        }
        for list_key in ["repositories", "covers"] {
            let lv = k.get(list_key);
            if !lv.is_nullish() && !lv.as_arr().is_some_and(|a| a.iter().all(|x| x.as_str().is_some())) {
                return Err(Error::InvalidTask(format!("policy.yaml: checks[{i}].{list_key} must be a list of strings")));
            }
        }
    }
    Ok(())
}

/// Does a registry entry apply to this repository (no `repositories`: every repository)?
fn check_applies(entry: &Value, repo_id: &str, remote: Option<&str>) -> bool {
    match entry.get("repositories").as_arr() {
        None => true,
        Some(globs) if globs.is_empty() => true,
        Some(globs) => {
            let rk = remote.map(remote_key).unwrap_or_default();
            globs.iter().any(|g| glob_match(&g.js_string(), repo_id) || (!rk.is_empty() && glob_match(&g.js_string(), &rk)))
        }
    }
}

/// The registry entry for check `id`, if the Policy defines one. `Err` when it is defined but
/// limited to other repositories.
pub fn registered_check(policy: &Value, id: &str, repo_id: &str, remote: Option<&str>) -> std::result::Result<Option<Value>, String> {
    let Some(entry) = policy.get("checks").as_arr().and_then(|a| a.iter().find(|c| c.get("id").is_str(id)).cloned()) else {
        return Ok(None);
    };
    if check_applies(&entry, repo_id, remote) {
        Ok(Some(entry))
    } else {
        let globs: Vec<String> = entry.get("repositories").as_arr().map(|a| a.iter().map(|x| x.js_string()).collect()).unwrap_or_default();
        Err(format!("check {id} is registered for other repositories ({})", globs.join(", ")))
    }
}

/// Check ids that rules require but neither `checks:` nor `probes:` defines.
pub fn unregistered_checks(policy: &Value) -> Vec<String> {
    let mut defined: Vec<String> = policy.get("checks").as_arr().map(|a| a.iter().map(|c| c.get("id").js_string()).collect()).unwrap_or_default();
    if let Some(probes) = policy.get("probes").as_arr() {
        for p in probes {
            defined.push(p.get("id").js_string());
        }
    }
    let mut out: Vec<String> = Vec::new();
    for r in policy.get("rules").as_arr().cloned().unwrap_or_default() {
        for c in r.get("require").get("checks").as_arr().cloned().unwrap_or_default() {
            let id = c.js_string();
            if !defined.contains(&id) && !out.contains(&id) {
                out.push(id);
            }
        }
    }
    out
}

/// Is the selected SDD outside what a matched rule accepts (`require.sdd`)?
pub fn sdd_mismatch(hint: &Value, sdd_name: &str) -> bool {
    hint.get("require").get("sdd").as_arr().is_some_and(|a| !a.is_empty() && !a.iter().any(|x| x.is_str(sdd_name)))
}

/// The asset index returned to the agent: what exists, where to read it (absolute paths in the
/// local read-only copy).
pub fn index(assets_engineering: &Value, tree: Option<&str>, sdd: &Value, home: &str) -> Result<Value> {
    let mut o = Obj::new().with("engineering", assets_engineering.clone()).with("root", Value::from(tree.map(String::from)));
    let mut rules = Vec::new();
    let mut skills = Vec::new();
    let mut baseline = Value::Null;
    let mut policy_md = Value::Null;
    let mut policy_yaml = Value::Null;
    if let Some(t) = tree {
        let mut files = Vec::new();
        walk_md(&join(&[t, "rules"]), &join(&[t, "rules"]), &mut files);
        files.sort();
        for f in files {
            let p = join(&[t, "rules", &f]);
            let title = first_heading(&read_text(&p).unwrap_or_default()).unwrap_or_else(|| basename(&f).trim_end_matches(".md").to_string());
            if f == "baseline.md" {
                baseline = Value::from(p.clone());
            }
            rules.push(Value::Obj(Obj::new().with("path", p).with("title", title)));
        }
        let sd = join(&[t, "skills"]);
        if let Ok(entries) = read_dir(&sd) {
            for e in entries.into_iter().filter(|e| e.is_dir) {
                let p = join(&[&sd, &e.name, "SKILL.md"]);
                if !exists(&p) {
                    continue;
                }
                let fm = frontmatter(&read_text(&p).unwrap_or_default());
                skills.push(Value::Obj(
                    Obj::new()
                        .with("name", fm.get("name").as_str().unwrap_or(&e.name).to_string())
                        .with("description", fm.get("description").as_str().unwrap_or("").to_string())
                        .with("path", p),
                ));
            }
        }
        let pm = join(&[t, "policy.md"]);
        if exists(&pm) {
            policy_md = Value::from(pm);
        }
        let py = join(&[t, "policy.yaml"]);
        if exists(&py) {
            policy_yaml = Value::from(py);
        }
    }
    let sdd_info = {
        let source = sdd.get("source").js_string();
        let entry = sdd.get("entry").js_string();
        let entry_path = match source.as_str() {
            "engineering" | "builtin" => tree.map(|t| join(&[t, &entry])),
            "project" => Some(join(&[home, &entry])),
            _ => None,
        };
        Value::Obj(
            Obj::new()
                .with("name", sdd.get("name").clone())
                .with("source", source.as_str())
                .with("entry_path", Value::from(entry_path))
                .with("host_entry", if source == "third_party" { Value::from(entry) } else { Value::Null })
                .with("version", sdd.get("version").clone()),
        )
    };
    o.set("baseline", baseline);
    o.set("policy_md", policy_md);
    o.set("policy_yaml", policy_yaml);
    o.set("rules", Value::Arr(rules));
    o.set("skills", Value::Arr(skills));
    o.set("sdd", sdd_info);
    o.set("policy_hints", Value::Arr(vec![]));
    Ok(Value::Obj(o))
}

/// Policy hints for (repo_id, remote, path) triples. Never blocks (D3).
pub fn policy_hints(policy: &Value, paths: &[(String, Option<String>, String)]) -> Vec<Value> {
    let mut out = Vec::new();
    let rules = policy.get("rules").as_arr().cloned().unwrap_or_default();
    for r in rules {
        let globs: Vec<String> = r.get("when").get("paths").concat_list().iter().filter(|g| !g.is_nullish()).map(|g| g.js_string()).collect();
        let repo_globs: Vec<String> = r.get("when").get("repositories").as_arr().map(|a| a.iter().map(|g| g.js_string()).collect()).unwrap_or_default();
        let mut by_repo: Vec<(String, Vec<String>)> = Vec::new();
        for (repo_id, remote, path) in paths {
            if !repo_globs.is_empty() {
                let rk = remote.as_deref().map(remote_key).unwrap_or_default();
                if !repo_globs.iter().any(|g| glob_match(g, repo_id) || (!rk.is_empty() && glob_match(g, &rk))) {
                    continue;
                }
            }
            if globs.iter().any(|g| glob_match(g, path)) {
                match by_repo.iter_mut().find(|(r, _)| r == repo_id) {
                    Some((_, v)) => v.push(path.clone()),
                    None => by_repo.push((repo_id.clone(), vec![path.clone()])),
                }
            }
        }
        for (repo_id, hits) in by_repo {
            let req = r.get("require");
            let mut parts = Vec::new();
            match req.get("approval").as_str() {
                Some("before_code") => parts.push("Harness requires an approval in Hub before code changes".to_string()),
                Some("before_merge") => parts.push("Harness requires an approval in Hub before merge".to_string()),
                _ => {}
            }
            if let Some(s) = req.get("sdd").as_arr().filter(|a| !a.is_empty()) {
                parts.push(format!("the team expects SDD {}", s.iter().map(|x| x.js_string()).collect::<Vec<_>>().join(" or ")));
            }
            if let Some(c) = req.get("checks").as_arr().filter(|a| !a.is_empty()) {
                parts.push(format!("checks {} must pass", c.iter().map(|x| x.js_string()).collect::<Vec<_>>().join(", ")));
            }
            if req.get("review").is_str("independent") {
                parts.push("an independent review is expected".into());
            }
            let reason = r.get("reason").as_str().map(|s| format!(" ({s})")).unwrap_or_default();
            let message = format!(
                "policy {} matches {} in {repo_id}: {}{reason}",
                r.get("id").js_string(),
                hits.join(", "),
                if parts.is_empty() { "see policy.md".to_string() } else { parts.join("; ") }
            );
            out.push(Value::Obj(
                Obj::new()
                    .with("rule", r.get("id").js_string())
                    .with("repo_id", repo_id.as_str())
                    .with("paths", Value::from(hits))
                    .with("message", message)
                    .with("require", req.or(Value::Obj(Obj::new()))),
            ));
        }
    }
    out
}
