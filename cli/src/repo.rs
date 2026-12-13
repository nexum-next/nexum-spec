//! Git observations of business repositories: root, credential-free remote, HEAD, branch and a
//! working-tree fingerprint that ignores the shared task data in `.harness/`.

use crate::error::Result;
use crate::util::{exists, find_repo_root, git, git_buffer, git_out, join, js_trim, resolve, sha256};
use crate::value::{Obj, Value};
use std::collections::HashMap;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{SystemTime, UNIX_EPOCH};

pub const HARNESS_DIR: &str = ".harness";

fn tree_cache() -> &'static Mutex<HashMap<(String, Vec<String>), Option<String>>> {
    static CACHE: OnceLock<Mutex<HashMap<(String, Vec<String>), Option<String>>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

fn observe_cache() -> &'static Mutex<HashMap<String, RepoState>> {
    static CACHE: OnceLock<Mutex<HashMap<String, RepoState>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

fn fingerprint_cache() -> &'static Mutex<HashMap<String, Value>> {
    static CACHE: OnceLock<Mutex<HashMap<String, Value>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

/// Clear cached repo observations, fingerprints, and content trees (call after running external commands that may modify files).
pub fn clear_tree_cache() {
    if let Ok(mut g) = tree_cache().lock() {
        g.clear();
    }
    if let Ok(mut g) = observe_cache().lock() {
        g.clear();
    }
    if let Ok(mut g) = fingerprint_cache().lock() {
        g.clear();
    }
}

fn exclude() -> String {
    format!(":(exclude){HARNESS_DIR}")
}

#[derive(Clone, Debug)]
pub struct RepoState {
    pub root: String,
    pub remote: Option<String>,
    pub head: Option<String>,
    pub branch: Option<String>,
    pub dirty: bool,
}

/// Remove user info that may carry credentials. `git@host:org/repo` (scp form) keeps the
/// conventional `git` user; any `user:password@` or token in a URL is dropped.
pub fn sanitize_remote(url: &str) -> String {
    let url = js_trim(url);
    if let Some(scheme_end) = url.find("://") {
        let rest = &url[scheme_end + 3..];
        let host_end = rest.find('/').unwrap_or(rest.len());
        let authority = &rest[..host_end];
        let host = match authority.rfind('@') {
            Some(at) => &authority[at + 1..],
            None => authority,
        };
        return format!("{}://{}{}", &url[..scheme_end], host, &rest[host_end..]);
    }
    // scp-like: [user[:pass]@]host:path
    if let Some(at) = url.find('@') {
        let colon = url.find(':');
        if colon.map(|c| c > at).unwrap_or(false) {
            let user = &url[..at];
            let user = user.split(':').next().unwrap_or(user);
            return format!("{user}@{}", &url[at + 1..]);
        }
        if let Some(c) = colon {
            if c < at {
                // user:pass@host:path
                let user = &url[..c];
                return format!("{user}@{}", &url[at + 1..]);
            }
        }
    }
    url.to_string()
}

/// Stable comparison key for remotes: lower-case host and path without `.git` and scheme/user.
pub fn remote_key(url: &str) -> String {
    let s = sanitize_remote(url).to_lowercase();
    let s = match s.find("://") {
        Some(i) => s[i + 3..].to_string(),
        None => s.replacen(':', "/", 1),
    };
    let s = match s.rfind('@') {
        Some(i) => s[i + 1..].to_string(),
        None => s,
    };
    s.trim_end_matches('/').trim_end_matches(".git").to_string()
}

pub fn head(root: &str) -> Result<Option<String>> {
    Ok(git(root, &["rev-parse", "--verify", "-q", "HEAD"], true)?.map(|s| js_trim(&s).to_string()).filter(|s| !s.is_empty()))
}

pub fn remote(root: &str) -> Result<Option<String>> {
    if let Some(u) = git(root, &["remote", "get-url", "origin"], true)?.filter(|s| !js_trim(s).is_empty()) {
        return Ok(Some(sanitize_remote(&u)));
    }
    let names = git(root, &["remote"], true)?.unwrap_or_default();
    if let Some(first) = names.lines().map(str::trim).find(|l| !l.is_empty()) {
        if let Some(u) = git(root, &["remote", "get-url", first], true)? {
            return Ok(Some(sanitize_remote(&u)));
        }
    }
    Ok(None)
}

fn untracked(root: &str) -> Result<Vec<String>> {
    let ex = exclude();
    let out = git_out(root, &["ls-files", "--others", "--exclude-standard", "-z", "--", ".", &ex])?;
    let mut files: Vec<String> = out.split('\0').filter(|s| !s.is_empty()).map(String::from).collect();
    files.sort();
    Ok(files)
}

/// Git tree id of the working tree content (tracked and untracked, honouring .gitignore), task
/// data in .harness/ excluded. Unlike `worktree_digest` it does not change when the same content
/// is committed, so it tells whether evidence still describes the current code. Built in a
/// temporary index and temporary object directory (with the real `.git/objects` as an alternate),
/// so `.git/` is never written — works even in sandboxes where `.git` is read-only. `None` when
/// git cannot build it.
pub fn content_tree(root: &str) -> Option<String> {
    content_tree_ignoring(root, &[])
}

/// Like `content_tree`, additionally excluding non-code globs (e.g. `docs/superpowers/plans/**`)
/// so plan/doc edits do not invalidate code verification evidence. Cached within a process.
pub fn content_tree_ignoring(root: &str, ignore: &[String]) -> Option<String> {
    let mut norm_ignore: Vec<String> = ignore.iter().map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect();
    norm_ignore.sort();
    norm_ignore.dedup();
    let cache_key = (root.to_string(), norm_ignore.clone());
    if let Ok(g) = tree_cache().lock() {
        if let Some(cached) = g.get(&cache_key) {
            return cached.clone();
        }
    }
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let nanos = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
    let tag = format!("nexum-tree-{}-{nanos}-{}", std::process::id(), COUNTER.fetch_add(1, Ordering::Relaxed));
    let tmp_dir = std::env::temp_dir().join(&tag);
    let tmp_index = tmp_dir.join("index");
    let tmp_objects = tmp_dir.join("objects");
    if std::fs::create_dir_all(&tmp_objects).is_err() {
        return None;
    }
    // Start from the real index so unchanged files are not re-hashed.
    if let Some(real) = git(root, &["rev-parse", "--git-path", "index"], true).ok().flatten() {
        let real = js_trim(&real).to_string();
        let real = if std::path::Path::new(&real).is_absolute() { real } else { join(&[root, &real]) };
        if exists(&real) {
            let _ = std::fs::copy(&real, &tmp_index);
        }
    }
    let real_objects = git(root, &["rev-parse", "--git-path", "objects"], true)
        .ok()
        .flatten()
        .map(|s| js_trim(&s).to_string())
        .filter(|s| !s.is_empty())
        .map(|p| if std::path::Path::new(&p).is_absolute() { p } else { join(&[root, &p]) });
    let ex = exclude();
    let run = |args: &[&str]| -> Option<String> {
        let mut cmd = Command::new("git");
        cmd.args(["-c", "advice.addEmbeddedRepo=false"])
            .args(args)
            .current_dir(root)
            .env("GIT_INDEX_FILE", &tmp_index)
            .env("GIT_OBJECT_DIRECTORY", &tmp_objects)
            .stdin(Stdio::null());
        if let Some(alt) = &real_objects {
            let sep = if cfg!(windows) { ";" } else { ":" };
            let combined = match std::env::var("GIT_ALTERNATE_OBJECT_DIRECTORIES") {
                Ok(prev) if !prev.is_empty() => format!("{alt}{sep}{prev}"),
                _ => alt.clone(),
            };
            cmd.env("GIT_ALTERNATE_OBJECT_DIRECTORIES", combined);
        }
        let o = cmd.output().ok()?;
        o.status.success().then(|| String::from_utf8_lossy(&o.stdout).into_owned())
    };
    let mut add_args: Vec<String> = vec!["add".into(), "-A".into(), "--".into(), ".".into(), ex];
    for g in &norm_ignore {
        add_args.push(format!(":(exclude,glob){g}"));
    }
    let add_refs: Vec<&str> = add_args.iter().map(String::as_str).collect();
    let mut rm_args: Vec<String> = vec!["rm".into(), "-r".into(), "-q".into(), "--cached".into(), "--ignore-unmatch".into(), "--".into(), HARNESS_DIR.into()];
    for g in &norm_ignore {
        rm_args.push(format!(":(glob){g}"));
    }
    let rm_refs: Vec<&str> = rm_args.iter().map(String::as_str).collect();
    let tree = run(&add_refs)
        .and_then(|_| run(&rm_refs))
        .and_then(|_| run(&["write-tree"]))
        .map(|s| js_trim(&s).to_string())
        .filter(|s| !s.is_empty());
    let _ = std::fs::remove_dir_all(&tmp_dir);
    if let Ok(mut g) = tree_cache().lock() {
        g.insert(cache_key, tree.clone());
    }
    tree
}

/// Tree id of a commit, when the commit is known locally.
pub fn commit_tree(root: &str, commit: &str) -> Option<String> {
    git(root, &["rev-parse", "--verify", "-q", &format!("{commit}^{{tree}}")], true).ok().flatten().map(|s| js_trim(&s).to_string()).filter(|s| !s.is_empty())
}

/// `{ head, dirty, worktree_digest, tree }` of the code (task data in .harness/ excluded).
#[allow(dead_code)]
pub fn candidate(root: &str) -> Result<Value> {
    candidate_ignoring(root, &[])
}

/// Like `candidate`, excluding additional non-code globs from `tree`.
pub fn candidate_ignoring(root: &str, ignore: &[String]) -> Result<Value> {
    let mut c = fingerprint(root)?;
    if let (Value::Obj(o), Some(t)) = (&mut c, content_tree_ignoring(root, ignore)) {
        o.set("tree", Value::from(t));
    }
    Ok(c)
}

/// `{ head, dirty, worktree_digest }` without the content tree (cheaper; cached per process).
fn fingerprint(root: &str) -> Result<Value> {
    if let Ok(g) = fingerprint_cache().lock() {
        if let Some(cached) = g.get(root) {
            return Ok(cached.clone());
        }
    }
    let ex = exclude();
    let h = head(root)?;
    let diff = if h.is_some() { git_buffer(root, &["diff", "--binary", "HEAD", "--", ".", &ex])? } else { Vec::new() };
    let staged = if h.is_some() { Vec::new() } else { git_buffer(root, &["diff", "--binary", "--cached", "--", ".", &ex])? };
    let files = untracked(root)?;
    let mut buf = Vec::new();
    buf.extend_from_slice(&diff);
    buf.extend_from_slice(&staged);
    for f in &files {
        buf.extend_from_slice(format!("\0untracked:{f}\0").as_bytes());
        if let Ok(bytes) = std::fs::read(join(&[root, f])) {
            buf.extend_from_slice(&bytes);
        }
    }
    let dirty = !diff.is_empty() || !staged.is_empty() || !files.is_empty();
    let val = Value::Obj(Obj::new().with("head", Value::from(h)).with("dirty", dirty).with("worktree_digest", sha256(&buf)));
    if let Ok(mut g) = fingerprint_cache().lock() {
        g.insert(root.to_string(), val.clone());
    }
    Ok(val)
}

pub fn observe(path: &str) -> Result<Option<RepoState>> {
    let p = resolve(&[path]);
    if !exists(&p) {
        return Ok(None);
    }
    let root = match find_repo_root(&p)? {
        Some(r) => r,
        None => return Ok(None),
    };
    if let Ok(g) = observe_cache().lock() {
        if let Some(cached) = g.get(&root) {
            return Ok(Some(cached.clone()));
        }
    }
    let head = head(&root)?;
    let branch = git(&root, &["symbolic-ref", "--short", "-q", "HEAD"], true)?.map(|s| js_trim(&s).to_string()).filter(|s| !s.is_empty());
    let ex = exclude();
    let status = git(&root, &["status", "--porcelain", "--", ".", &ex], true)?.unwrap_or_default();
    let dirty = !js_trim(&status).is_empty();
    let st = RepoState { remote: remote(&root)?, head, branch, dirty, root: root.clone() };
    if let Ok(mut g) = observe_cache().lock() {
        g.insert(root, st.clone());
    }
    Ok(Some(st))
}

/// Files changed since `base` (committed, staged, unstaged and untracked), task data excluded.
pub fn changed_files(root: &str, base: Option<&str>) -> Result<Vec<String>> {
    let ex = exclude();
    let mut all: Vec<String> = Vec::new();
    let tracked = match base {
        Some(b) if git(root, &["cat-file", "-e", &format!("{b}^{{commit}}")], true)?.is_some() => {
            git_out(root, &["diff", "--name-only", "-z", b, "--", ".", &ex])?
        }
        _ => {
            if head(root)?.is_some() {
                git(root, &["diff", "--name-only", "-z", "HEAD", "--", ".", &ex], true)?.unwrap_or_default()
            } else {
                git(root, &["diff", "--cached", "--name-only", "-z", "--", ".", &ex], true)?.unwrap_or_default()
            }
        }
    };
    for f in tracked.split('\0').filter(|s| !s.is_empty()).map(String::from).chain(untracked(root)?) {
        if !all.contains(&f) {
            all.push(f);
        }
    }
    all.sort();
    Ok(all)
}

/// Files added or modified under a specific subdirectory (including `.harness/specs`) since `base`.
/// Unlike `changed_files`, this does not exclude `.harness/`, so task-local specs can be detected
/// incrementally without pulling in historical specs committed in earlier tasks.
pub fn changed_under(root: &str, base: Option<&str>, subdir: &str) -> Result<Vec<String>> {
    let mut all: Vec<String> = Vec::new();
    let tracked = match base {
        Some(b) if git(root, &["cat-file", "-e", &format!("{b}^{{commit}}")], true)?.is_some() => {
            git(root, &["diff", "--name-only", "-z", b, "--", subdir], true)?.unwrap_or_default()
        }
        _ => {
            if head(root)?.is_some() {
                git(root, &["diff", "--name-only", "-z", "HEAD", "--", subdir], true)?.unwrap_or_default()
            } else {
                git(root, &["diff", "--cached", "--name-only", "-z", "--", subdir], true)?.unwrap_or_default()
            }
        }
    };
    let untracked_sub = git(root, &["ls-files", "--others", "--exclude-standard", "-z", "--", subdir], true)?.unwrap_or_default();
    for f in tracked.split('\0').chain(untracked_sub.split('\0')).filter(|s| !s.is_empty()).map(String::from) {
        if !all.contains(&f) {
            all.push(f);
        }
    }
    all.sort();
    Ok(all)
}

/// Common `.git` directory shared across a repository and all of its `git worktree` checkouts.
pub fn git_common_dir(root: &str) -> Option<String> {
    let raw = git(root, &["rev-parse", "--git-common-dir"], true).ok().flatten()?;
    let trimmed = js_trim(&raw);
    if trimmed.is_empty() {
        return None;
    }
    let resolved = if std::path::Path::new(trimmed).is_absolute() {
        trimmed.to_string()
    } else {
        resolve(&[root, trimmed])
    };
    Some(resolved)
}

/// Is `rel` tracked and unchanged at HEAD?
pub fn committed_unchanged(root: &str, rel: &str) -> Result<bool> {
    if git(root, &["ls-files", "--error-unmatch", "--", rel], true)?.is_none() {
        return Ok(false);
    }
    let status = git(root, &["status", "--porcelain", "--", rel], true)?.unwrap_or_default();
    Ok(js_trim(&status).is_empty())
}

/// A repository id from the remote (`backend` for git@host:org/backend.git) or directory name.
pub fn derive_id(state: &RepoState) -> String {
    let name = match &state.remote {
        Some(r) => remote_key(r).rsplit('/').next().unwrap_or("").to_string(),
        None => crate::util::basename(&state.root),
    };
    let mut id: String = name
        .to_lowercase()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || c == '.' || c == '_' || c == '-' { c } else { '-' })
        .collect();
    id = id.trim_matches(|c| c == '-' || c == '.' || c == '_').to_string();
    if id.is_empty() {
        id = "repo".into();
    }
    id.chars().take(64).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn remotes_lose_credentials() {
        assert_eq!(sanitize_remote("https://user:tok@github.com/a/b.git"), "https://github.com/a/b.git");
        assert_eq!(sanitize_remote("https://x-access-token:ghs_abc@github.com/a/b"), "https://github.com/a/b");
        assert_eq!(sanitize_remote("git@github.com:a/b.git"), "git@github.com:a/b.git");
        assert_eq!(sanitize_remote("ssh://git@host:22/a/b.git"), "ssh://host:22/a/b.git");
        assert_eq!(sanitize_remote("/srv/repos/b"), "/srv/repos/b");
        assert_eq!(remote_key("git@github.com:A/B.git"), remote_key("https://github.com/a/b"));
    }
}
