//! Context Engine (`nexum context`): enterprise context delivery for any SDD (native / Superpowers).
//! Supplies L0 hard invariants, L1 reference paths and the Eval gate checklist — zero workflow
//! control instructions, so the native agent or Superpowers remains the sole controller.
//! Records a lightweight local session anchor (outside Git) so `nexum eval` inherits the pre-work
//! `base_commit`, requirement query, pinned asset commit and keyword-matched policies.

use crate::anchor;
use crate::assets;
use crate::error::{Error, Result};
use crate::proto;
use crate::repo;
use crate::util::{cwd, find_repo_root, relative, resolve};
use crate::value::{Obj, Value};

const USAGE: &str = "nexum context [--config <file>] [--state-dir <dir>] [--paths <file>...] [--query <text>] [--mode auto|lite|full] [--sdd <name>] [--diff] [--budget <tokens>] [--no-anchor] [--json]";

struct CtxArgs {
    paths: Vec<String>,
    query: Option<String>,
    mode: Option<String>,
    sdd: Option<String>,
    diff: bool,
    budget: usize,
    no_anchor: bool,
    json: bool,
    help: bool,
}

fn parse_args(args: &[String]) -> Result<CtxArgs> {
    let mut out = CtxArgs {
        paths: Vec::new(),
        query: None,
        mode: None,
        sdd: None,
        diff: false,
        budget: 1500,
        no_anchor: false,
        json: false,
        help: false,
    };
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "-h" | "--help" | "help" => {
                out.help = true;
                return Ok(out);
            }
            "--diff" => out.diff = true,
            "--no-anchor" => out.no_anchor = true,
            "--json" => out.json = true,
            "--paths" => {
                while i + 1 < args.len() && !args[i + 1].starts_with("--") {
                    i += 1;
                    out.paths.extend(args[i].split(',').map(|s| s.trim().to_string()).filter(|s| !s.is_empty()));
                }
            }
            "--query" => {
                i += 1;
                let v = args.get(i).ok_or_else(|| Error::Usage(format!("--query needs a value\n{USAGE}")))?;
                out.query = Some(v.clone());
            }
            "--mode" => {
                i += 1;
                let v = args.get(i).ok_or_else(|| Error::Usage(format!("--mode needs auto, lite or full\n{USAGE}")))?;
                if !["auto", "lite", "full"].contains(&v.as_str()) {
                    return Err(Error::Usage(format!("--mode must be auto, lite or full (got {v:?})\n{USAGE}")));
                }
                out.mode = Some(v.clone());
            }
            "--sdd" => {
                i += 1;
                let v = args.get(i).ok_or_else(|| Error::Usage(format!("--sdd needs a value\n{USAGE}")))?;
                out.sdd = Some(v.clone());
            }
            "--budget" => {
                i += 1;
                let v = args.get(i).ok_or_else(|| Error::Usage(format!("--budget needs a positive integer\n{USAGE}")))?;
                out.budget = v.parse::<usize>().ok().filter(|&n| n >= 100).ok_or_else(|| Error::Usage(format!("--budget must be >= 100\n{USAGE}")))?;
            }
            other => return Err(Error::Usage(format!("unknown argument {other:?}\n{USAGE}"))),
        }
        i += 1;
    }
    Ok(out)
}

pub fn run(args: &[String]) -> (String, i32) {
    let parsed = match parse_args(args) {
        Ok(a) => a,
        Err(e) => return (format!("error: {}\n", e.message()), e.exit_code()),
    };
    if parsed.help {
        return (format!("{USAGE}\n"), 0);
    }
    let json = parsed.json;
    match execute(&parsed) {
        Ok((_, data)) if json => (proto::ok_response("context", Value::Obj(data), &[]), 0),
        Ok((text, _)) => (text, 0),
        Err(e) if json => (proto::error_response("context", &e, &[]), e.exit_code()),
        Err(e) => (format!("error: {}\n", e.message()), e.exit_code()),
    }
}

pub fn execute_raw(home: &str, paths: &[String], query: Option<&str>, diff: bool, budget_tokens: usize) -> Result<(String, Obj)> {
    execute_raw_opts(home, paths, query, diff, budget_tokens, None, None, true)
}

pub fn execute_raw_with_anchor(
    home: &str,
    paths: &[String],
    query: Option<&str>,
    diff: bool,
    budget_tokens: usize,
    record_anchor: bool,
) -> Result<(String, Obj)> {
    execute_raw_opts(home, paths, query, diff, budget_tokens, None, None, record_anchor)
}

pub fn execute_raw_opts(
    home: &str,
    paths: &[String],
    query: Option<&str>,
    diff: bool,
    budget_tokens: usize,
    mode: Option<&str>,
    explicit_sdd: Option<&str>,
    record_anchor: bool,
) -> Result<(String, Obj)> {
    let state = repo::observe(home)?.ok_or_else(|| Error::Usage(format!("{home} is not inside a git repository")))?;
    let repo_id = repo::derive_id(&state);
    let mut target_paths: Vec<String> = paths.iter().map(|p| relative(home, &resolve(&[&cwd(), p]))).collect();
    if diff || (target_paths.is_empty() && query.is_none()) {
        for f in repo::changed_files(home, None)? {
            if !target_paths.contains(&f) {
                target_paths.push(f);
            }
        }
    }
    let loaded = assets::for_new_task(home)?;
    let tree = loaded.tree.as_deref().ok_or_else(|| Error::Other("no engineering assets available".into()))?;
    let policy = assets::read_policy(tree)?;
    let matches = assets::policy_matches_context(&policy, &repo_id, state.remote.as_deref(), &target_paths, query);
    let idx = assets::index(&loaded.engineering, Some(tree), &Value::Obj(Obj::new()), home)?;

    let mut rule_filter: Vec<String> = Vec::new();
    let mut skill_filter: Vec<String> = Vec::new();
    let mut eval_checks: Vec<String> = Vec::new();
    let mut sdd_reqs: Vec<Vec<String>> = Vec::new();
    let mut needs_review = false;
    let mut matched_rule_ids: Vec<String> = Vec::new();
    for m in &matches {
        matched_rule_ids.push(m.get("rule").js_string());
        let req = m.get("require");
        if let Some(sdds) = req.get("sdd").as_arr().filter(|a| !a.is_empty()) {
            sdd_reqs.push(sdds.iter().map(|x| x.js_string()).collect());
        }
        for r in req.get("rules").as_arr().cloned().unwrap_or_default() {
            let s = r.js_string();
            if !rule_filter.contains(&s) {
                rule_filter.push(s);
            }
        }
        for sk in req.get("skills").as_arr().cloned().unwrap_or_default() {
            let s = sk.js_string();
            if !skill_filter.contains(&s) {
                skill_filter.push(s);
            }
        }
        for c in req.get("checks").as_arr().cloned().unwrap_or_default() {
            let s = c.js_string();
            if !eval_checks.contains(&s) {
                eval_checks.push(s);
            }
        }
        if req.get("review").is_str("independent") {
            needs_review = true;
        }
    }
    // Always include repository-local `.harness/config.yaml` checks and baseline portable probes
    // so standard Lite tasks get real program-backed verification too.
    for cid in assets::repo_check_ids(home) {
        if !eval_checks.contains(&cid) {
            eval_checks.push(cid);
        }
    }
    for pid in assets::baseline_probe_ids(&policy, &repo_id, state.remote.as_deref()) {
        if !eval_checks.contains(&pid) {
            eval_checks.push(pid);
        }
    }

    // Collect L0 invariants within token budget (ASCII ~4 chars/token, non-ASCII ~1.5 chars/token).
    let estimate_tokens = |s: &str| -> usize {
        let mut ascii = 0usize;
        let mut non_ascii = 0usize;
        for ch in s.chars() {
            if ch.is_ascii() {
                ascii += 1;
            } else {
                non_ascii += 1;
            }
        }
        (ascii + 3) / 4 + (non_ascii * 2 + 2) / 3 + 2
    };
    let mut used_tokens = 0usize;
    let mut truncated = false;
    let mut inv_groups: Vec<(String, String, Vec<String>)> = Vec::new();
    let mut ref_rules: Vec<String> = Vec::new();

    for r in idx.get("rules").as_arr().cloned().unwrap_or_default() {
        let abs = r.get("path").js_string();
        let rid = assets::rule_id_of(tree, &abs);
        let is_always = rid == "baseline" || abs.ends_with("/baseline.md") || assets::frontmatter_always(&abs);
        let include = if !rule_filter.is_empty() {
            is_always || rule_filter.iter().any(|wanted| wanted == &rid || abs.ends_with(&format!("/{wanted}.md")))
        } else {
            // When no domain policy matched, inject only baseline and `always: true` rules — zero domain noise.
            is_always
        };
        if !include {
            continue;
        }
        ref_rules.push(abs.clone());
        let invs = assets::rule_invariants(&abs);
        let mut kept = Vec::new();
        for item in invs {
            let cost = estimate_tokens(&item);
            if used_tokens + cost > budget_tokens {
                truncated = true;
                break;
            }
            used_tokens += cost;
            kept.push(item);
        }
        if !kept.is_empty() {
            inv_groups.push((rid, abs, kept));
        }
    }

    let mut ref_skills: Vec<(String, String)> = Vec::new();
    for s in idx.get("skills").as_arr().cloned().unwrap_or_default() {
        let name = s.get("name").js_string();
        let path = s.get("path").js_string();
        let include_skill = if !skill_filter.is_empty() {
            skill_filter.contains(&name) || assets::frontmatter_always(&path)
        } else {
            assets::frontmatter_always(&path)
        };
        if include_skill {
            ref_skills.push((name, path));
        }
    }

    let (active_waivers, _) = assets::partition_waivers(home);
    let mut eval_items: Vec<Value> = Vec::new();
    for cid in &eval_checks {
        let kind = if let Some(pr) = assets::registered_probe(&policy, cid, &repo_id, state.remote.as_deref()) {
            format!("probe: {}", pr.get("description").as_str().unwrap_or(&pr.get("pattern").js_string()))
        } else if let Ok(Some(entry)) = assets::registered_check(&policy, cid, &repo_id, state.remote.as_deref()) {
            format!("program: `{}`", entry.get("command").js_string())
        } else if let Some(cmd) = assets::repo_check_command(home, cid) {
            format!("repo command: `{cmd}`")
        } else {
            "unregistered (supply command or result)".to_string()
        };
        let waived = active_waivers.iter().any(|w| w.get("id").is_str(cid));
        eval_items.push(Value::Obj(Obj::new().with("id", cid.as_str()).with("how", kind).with("waived", waived)));
    }

    // Policy-suggested SDD (high-risk policy -> required SDD) and optional explicit user override
    // (`--mode lite|full` or `--sdd <name>`).
    let policy_required_sdd: Option<String> = if !sdd_reqs.is_empty() {
        let common: Vec<String> = sdd_reqs[0]
            .iter()
            .filter(|cand| sdd_reqs[1..].iter().all(|other| other.contains(cand)))
            .cloned()
            .collect();
        common.into_iter().next().or_else(|| sdd_reqs[0].first().cloned())
    } else {
        None
    };

    let user_requested_sdd: Option<String> = match (explicit_sdd, mode) {
        (Some(s), _) => Some(match s {
            "lite" => "native".to_string(),
            "full" => "superpowers".to_string(),
            other => other.to_string(),
        }),
        (None, Some("lite")) => Some("native".to_string()),
        (None, Some("full")) => Some("superpowers".to_string()),
        _ => None,
    };

    let sp_version = assets::detect_superpowers_version();
    let mut override_policy_note: Option<String> = None;

    let (suggested_method, method_label): (Value, &'static str) = if let Some(req_name) = &user_requested_sdd {
        if let Some(pol_sdd) = &policy_required_sdd {
            if pol_sdd != req_name {
                override_policy_note = Some(format!(
                    "matched policy ({}) recommends `{pol_sdd}`; recorded as user override (`selected_by: user`)",
                    matched_rule_ids.join(", ")
                ));
            }
        }
        let mut o = if req_name == "native" {
            Obj::new()
                .with("name", "native")
                .with("tier", "user-override")
                .with("source", "third_party")
                .with("entry", "host:native")
                .with("path", Value::Null)
                .with("selected_by", "user")
                .with("reason", "user explicitly selected Lite SDD — follow native agent workflow; do NOT invoke Superpowers")
        } else if req_name == "superpowers" {
            let mut m = Obj::new()
                .with("name", "superpowers")
                .with("tier", "user-override")
                .with("source", "third_party")
                .with("entry", "superpowers:brainstorming")
                .with("path", Value::Null)
                .with("selected_by", "user")
                .with("installed", sp_version.is_some())
                .with("reason", "user explicitly selected Full SDD — follow Superpowers natively");
            if let Some(v) = &sp_version {
                m.set("version", Value::from(v.as_str()));
            }
            m
        } else {
            let local_sdd = crate::util::join(&[tree, "sdd", req_name, "SKILL.md"]);
            let path = if crate::util::exists(&local_sdd) { Some(local_sdd) } else { None };
            let source = if path.is_some() { "engineering" } else { "third_party" };
            Obj::new()
                .with("name", req_name.as_str())
                .with("tier", "user-override")
                .with("source", source)
                .with("path", Value::from(path))
                .with("selected_by", "user")
                .with("reason", format!("user explicitly selected SDD `{req_name}`"))
        };
        if let Some(n) = &override_policy_note {
            o.set("policy_note", Value::from(n.as_str()));
        }
        (Value::Obj(o), "Method (user-selected)")
    } else if let Some(name) = &policy_required_sdd {
        let local_sdd = crate::util::join(&[tree, "sdd", name, "SKILL.md"]);
        let path = if crate::util::exists(&local_sdd) { Some(local_sdd) } else { None };
        let source = if path.is_some() { "engineering" } else { "third_party" };
        let mut o = Obj::new()
            .with("name", name.as_str())
            .with("tier", "high-risk")
            .with("source", source)
            .with("path", Value::from(path))
            .with("reason", format!("matched policy ({}) recommends `{name}` (Full SDD)", matched_rule_ids.join(", ")));
        if name == "superpowers" {
            o.set("installed", Value::Bool(sp_version.is_some()));
            if let Some(v) = &sp_version {
                o.set("version", Value::from(v.as_str()));
            }
        }
        (Value::Obj(o), "Method (suggested)")
    } else {
        (
            Value::Obj(
                Obj::new()
                    .with("name", "native")
                    .with("tier", "standard")
                    .with("source", "third_party")
                    .with("entry", "host:native")
                    .with("path", Value::Null)
                    .with("reason", "no high-risk policy matched — follow native agent workflow (Lite SDD; no extra ceremony)"),
            ),
            "Method (suggested)",
        )
    };

    if record_anchor {
        anchor::record_context(
            home,
            state.head.as_deref(),
            query,
            &target_paths,
            &loaded.engineering,
            &matched_rule_ids,
            user_requested_sdd.as_deref(),
            user_requested_sdd.as_ref().map(|_| "user"),
        );
    }

    // Render concise human/agent text (zero workflow control instructions).
    let eng_label = match loaded.engineering.get("source").as_str() {
        Some("config") => {
            let c = loaded.engineering.get("commit").js_string();
            let short = &c[..8.min(c.len())];
            format!("{}@{short}", loaded.engineering.get("repository").js_string())
        }
        _ => format!("builtin@{}", loaded.engineering.get("version").js_string()),
    };
    let mut lines: Vec<String> = Vec::new();
    let pol_label = if matched_rule_ids.is_empty() { "none".to_string() } else { matched_rule_ids.join(", ") };
    lines.push(format!("Nexum Context (assets: {eng_label}, policy: {pol_label})"));
    {
        let m_name = suggested_method.get("name").js_string();
        let m_tier = suggested_method.get("tier").js_string();
        let m_reason = suggested_method.get("reason").js_string();
        lines.push(String::new());
        lines.push(format!("{method_label}: {m_name} [{m_tier}] — {m_reason}"));
        if let Some(p) = suggested_method.get("path").as_str() {
            lines.push(format!("  - Guide: {p}"));
        }
        if m_name == "superpowers" {
            match &sp_version {
                Some(v) => lines.push(format!("  - Host plugin: superpowers@{v} (installed)")),
                None => lines.push(
                    "  - Status: NOT installed in host plugin cache — install first (Claude Code: `/plugin install superpowers@claude-plugins-official`; Codex: `/plugins` -> search superpowers), or switch to Lite (`--mode lite`). Do NOT manually fabricate `docs/superpowers/`.".into(),
                ),
            }
        }
        if let Some(note) = &override_policy_note {
            lines.push(format!("  - Note: {note}"));
        }
    }
    if !inv_groups.is_empty() {
        lines.push(String::new());
        lines.push("Invariants (must hold):".into());
        for (rid, _, items) in &inv_groups {
            lines.push(format!("  [{rid}]"));
            for it in items {
                lines.push(format!("  - {it}"));
            }
        }
        if truncated {
            lines.push("  (budget limit reached; read full rule files below if needed)".into());
        }
    }
    if !ref_skills.is_empty() || !ref_rules.is_empty() {
        lines.push(String::new());
        lines.push("Reference (read on demand):".into());
        for (name, path) in &ref_skills {
            lines.push(format!("  - Skill {name}: {path}"));
        }
        for path in &ref_rules {
            lines.push(format!("  - Rule: {path}"));
        }
    }
    if !eval_items.is_empty() || needs_review {
        lines.push(String::new());
        lines.push("Eval gate (run `nexum eval` before handover):".into());
        for item in &eval_items {
            let w = if item.get("waived").truthy() { " [WAIVED]" } else { "" };
            lines.push(format!("  - {} ({}){w}", item.get("id").js_string(), item.get("how").js_string()));
        }
        if needs_review {
            lines.push("  - independent-review (rubric: verify AC coverage and invariants above; scope strictly to diff, pass `--review passed --note \"...\"` to `nexum eval`)".into());
        }
    }
    let text = format!("{}\n", lines.join("\n"));

    let inv_json: Vec<Value> = inv_groups
        .into_iter()
        .map(|(rid, path, items)| Value::Obj(Obj::new().with("id", rid).with("path", path).with("invariants", Value::from(items))))
        .collect();
    let skill_json: Vec<Value> = ref_skills
        .into_iter()
        .map(|(name, path)| Value::Obj(Obj::new().with("name", name).with("path", path)))
        .collect();
    let data = Obj::new()
        .with("engineering", loaded.engineering)
        .with("repo_id", repo_id)
        .with("paths", Value::from(target_paths))
        .with("matched_policies", Value::Arr(matches))
        .with("suggested_method", suggested_method)
        .with("invariants", Value::Arr(inv_json))
        .with("skills", Value::Arr(skill_json))
        .with("eval", Value::Arr(eval_items))
        .with("independent_review", needs_review)
        .with("budget_truncated", truncated);
    Ok((text, data))
}

fn execute(a: &CtxArgs) -> Result<(String, Obj)> {
    let c = cwd();
    let home = find_repo_root(&c)?.ok_or_else(|| Error::Usage(format!("{c} is not inside a git repository")))?;
    execute_raw_opts(
        &home,
        &a.paths,
        a.query.as_deref(),
        a.diff,
        a.budget,
        a.mode.as_deref(),
        a.sdd.as_deref(),
        !a.no_anchor,
    )
}
