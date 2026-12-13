//! Lightweight local session anchor bridging `nexum context` (pre-work) and `nexum eval`
//! (post-work) without polluting Git or creating `.harness/tasks/` directories prematurely.
//!
//! Storage strategy (worktree-aware & sandbox-safe):
//! 1. Prefer `<git-common-dir>/nexum-spec/` — invisible to `git status`, shared across all
//!    `git worktree` checkouts (so Superpowers worktrees inherit pre-work context seamlessly).
//! 2. Fall back to `<cache_dir>/anchors/<repo_key>/` when `.git/` is read-only (e.g. Codex
//!    `workspace-write` sandboxes).

use crate::assets;
use crate::repo;
use crate::store;
use crate::util::{exists, join, mkdir_p, now_iso, read_text, sha256};
use crate::value::{parse_json, to_json, Obj, Value};

#[derive(Clone, Debug)]
pub struct Anchor {
    pub started_at: String,
    pub updated_at: String,
    pub base_commit: Option<String>,
    pub query: Option<String>,
    pub planned_paths: Vec<String>,
    pub matched_policies: Vec<String>,
    pub engineering: Value,
    pub requested_sdd: Option<String>,
    pub selected_by: Option<String>,
    pub task_id: Option<String>,
    pub finalized: bool,
}

fn repo_key(home: &str) -> String {
    let basis = repo::git_common_dir(home).unwrap_or_else(|| home.to_string());
    let digest = sha256(basis.as_bytes());
    digest["sha256:".len()..][..16].to_string()
}

fn common_dir_base(home: &str) -> Option<String> {
    repo::git_common_dir(home).map(|d| join(&[&d, "nexum-spec"]))
}

fn cache_dir_base(home: &str) -> String {
    join(&[&assets::cache_dir_for(home), "anchors", &repo_key(home)])
}

fn try_write_file(dir: &str, name: &str, body: &str) -> bool {
    if mkdir_p(dir).is_err() {
        return false;
    }
    std::fs::write(join(&[dir, name]), body).is_ok()
}

fn state_dir_anchor_base() -> Option<String> {
    store::state_dir_override().map(|sd| join(&[&sd, "local", "anchors"]))
}

/// Shared hook state directory path for a session (isolated per `--state-dir`, else worktree-aware, falling back to cache dir).
pub fn hook_state_paths(home: &str, session: &str) -> Vec<String> {
    let fname = format!("{session}.json");
    if let Some(sd) = state_dir_anchor_base() {
        return vec![join(&[&sd, "hook-state", &fname])];
    }
    let mut out = Vec::new();
    if let Some(cd) = common_dir_base(home) {
        out.push(join(&[&cd, "hook-state", &fname]));
    }
    out.push(join(&[&cache_dir_base(home), "hook-state", &fname]));
    out
}

pub fn save_hook_state(home: &str, session: &str, body: &str) {
    let fname = format!("{session}.json");
    if let Some(sd) = state_dir_anchor_base() {
        let _ = try_write_file(&join(&[&sd, "hook-state"]), &fname, body);
        return;
    }
    if let Some(cd) = common_dir_base(home) {
        if try_write_file(&join(&[&cd, "hook-state"]), &fname, body) {
            return;
        }
    }
    let _ = try_write_file(&join(&[&cache_dir_base(home), "hook-state"]), &fname, body);
}

fn anchor_candidates(home: &str) -> Vec<String> {
    if let Some(sd) = state_dir_anchor_base() {
        return vec![join(&[&sd, "active-context.json"])];
    }
    let mut out = Vec::new();
    if let Some(cd) = common_dir_base(home) {
        out.push(join(&[&cd, "active-context.json"]));
    }
    out.push(join(&[&cache_dir_base(home), "active-context.json"]));
    out
}

fn parse_anchor(raw: &str) -> Option<Anchor> {
    let v = parse_json(raw).ok()?;
    let started_at = v.get("started_at").as_str()?.to_string();
    let updated_at = v.get("updated_at").as_str().unwrap_or(&started_at).to_string();
    let base_commit = v.get("base_commit").as_str().filter(|s| !s.is_empty()).map(String::from);
    let query = v.get("query").as_str().filter(|s| !s.trim().is_empty()).map(String::from);
    let planned_paths = v
        .get("planned_paths")
        .as_arr()
        .map(|a| a.iter().filter_map(|x| x.as_str().map(String::from)).collect())
        .unwrap_or_default();
    let matched_policies = v
        .get("matched_policies")
        .as_arr()
        .map(|a| a.iter().filter_map(|x| x.as_str().map(String::from)).collect())
        .unwrap_or_default();
    let engineering = v.get("engineering").clone();
    let requested_sdd = v.get("requested_sdd").as_str().filter(|s| !s.is_empty()).map(String::from);
    let selected_by = v.get("selected_by").as_str().filter(|s| !s.is_empty()).map(String::from);
    let task_id = v.get("task_id").as_str().filter(|s| !s.is_empty()).map(String::from);
    let finalized = v.get("finalized").truthy();
    Some(Anchor {
        started_at,
        updated_at,
        base_commit,
        query,
        planned_paths,
        matched_policies,
        engineering,
        requested_sdd,
        selected_by,
        task_id,
        finalized,
    })
}

fn save_anchor(home: &str, a: &Anchor) {
    let body = to_json(&Value::Obj(
        Obj::new()
            .with("started_at", a.started_at.as_str())
            .with("updated_at", a.updated_at.as_str())
            .with("base_commit", Value::from(a.base_commit.clone()))
            .with("query", Value::from(a.query.clone()))
            .with("planned_paths", Value::from(a.planned_paths.clone()))
            .with("matched_policies", Value::from(a.matched_policies.clone()))
            .with("engineering", a.engineering.clone())
            .with("requested_sdd", Value::from(a.requested_sdd.clone()))
            .with("selected_by", Value::from(a.selected_by.clone()))
            .with("task_id", Value::from(a.task_id.clone()))
            .with("finalized", a.finalized),
    ));
    if let Some(sd) = state_dir_anchor_base() {
        let _ = try_write_file(&sd, "active-context.json", &body);
        return;
    }
    if let Some(cd) = common_dir_base(home) {
        if try_write_file(&cd, "active-context.json", &body) {
            return;
        }
    }
    let _ = try_write_file(&cache_dir_base(home), "active-context.json", &body);
}

/// Load the newest valid local anchor for `home` (if any).
pub fn load(home: &str) -> Option<Anchor> {
    let mut best: Option<Anchor> = None;
    for path in anchor_candidates(home) {
        if !exists(&path) {
            continue;
        }
        if let Ok(text) = read_text(&path) {
            if let Some(a) = parse_anchor(&text) {
                let take = match &best {
                    None => true,
                    Some(prev) => a.updated_at > prev.updated_at,
                };
                if take {
                    best = Some(a);
                }
            }
        }
    }
    best
}

fn commit_is_ancestor(home: &str, ancestor: &str) -> bool {
    crate::util::git(home, &["merge-base", "--is-ancestor", ancestor, "HEAD"], true)
        .ok()
        .flatten()
        .is_some()
}

/// Record or merge pre-work context into the local session anchor.
/// Preserves the original `base_commit` and pinned `engineering` commit during an active task,
/// and starts a fresh anchor when a previous task was finalized and a new query arrives (or
/// when HEAD moved to an unrelated history).
pub fn record_context(
    home: &str,
    head_commit: Option<&str>,
    query: Option<&str>,
    planned_paths: &[String],
    engineering: &Value,
    matched_policies: &[String],
    requested_sdd: Option<&str>,
    selected_by: Option<&str>,
) {
    let now = now_iso();
    let clean_query = query.map(|q| q.trim()).filter(|q| !q.is_empty()).map(String::from);
    let existing = load(home);

    let should_merge = match &existing {
        Some(prev) => {
            let base_ok = match &prev.base_commit {
                Some(b) => head_commit == Some(b.as_str()) || commit_is_ancestor(home, b),
                None => head_commit.is_none(),
            };
            let new_task_after_finalize = prev.finalized
                && (clean_query.as_deref().is_some_and(|q| prev.query.as_deref() != Some(q))
                    || (head_commit.is_some() && prev.base_commit.as_deref() != head_commit));
            base_ok && !new_task_after_finalize
        }
        None => false,
    };

    let next = if should_merge {
        let mut a = existing.unwrap();
        a.updated_at = now;
        if a.query.is_none() {
            a.query = clean_query;
        }
        for p in planned_paths {
            if !p.is_empty() && !a.planned_paths.contains(p) {
                a.planned_paths.push(p.clone());
            }
        }
        for r in matched_policies {
            if !r.is_empty() && !a.matched_policies.contains(r) {
                a.matched_policies.push(r.clone());
            }
        }
        if let Some(s) = requested_sdd.filter(|s| !s.is_empty()) {
            a.requested_sdd = Some(s.to_string());
        }
        if let Some(by) = selected_by.filter(|s| !s.is_empty()) {
            a.selected_by = Some(by.to_string());
        }
        a
    } else {
        Anchor {
            started_at: now.clone(),
            updated_at: now,
            base_commit: head_commit.map(String::from),
            query: clean_query,
            planned_paths: planned_paths.iter().filter(|p| !p.is_empty()).cloned().collect(),
            matched_policies: matched_policies.iter().filter(|r| !r.is_empty()).cloned().collect(),
            engineering: engineering.clone(),
            requested_sdd: requested_sdd.filter(|s| !s.is_empty()).map(String::from),
            selected_by: selected_by.filter(|s| !s.is_empty()).map(String::from),
            task_id: None,
            finalized: false,
        }
    };
    save_anchor(home, &next);
}

/// Associate the active anchor with a created/reused task id and mark whether it was finalized.
pub fn bind_task(home: &str, task_id: &str, finalized: bool) {
    let Some(mut a) = load(home) else {
        return;
    };
    a.updated_at = now_iso();
    a.task_id = Some(task_id.to_string());
    a.finalized = finalized;
    save_anchor(home, &a);
}
