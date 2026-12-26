//! Authoring & governance toolchain:
//! - `nexum assets lint [dir]` — validates an engineering asset repository (policy.yaml, probes,
//!   rule references, skill references, L0 invariant budget).
//! - `nexum policy explain --paths <file>... [--query <text>] [--json]` — previews exactly which
//!   rules, L0 invariants, checks, probes, waivers and tree_ignore globs apply.

use crate::assets;
use crate::context;
use crate::error::{Error, Result};
use crate::proto;
use crate::util::{cwd, exists, find_repo_root, join, read_dir, resolve};
use crate::value::{Obj, Value};

const ASSETS_USAGE: &str = "nexum assets lint [<dir>] [--json]";
const POLICY_USAGE: &str = "nexum policy explain [--config <file>] --paths <file>... [--query <text>] [--json]";

pub fn run_assets(args: &[String]) -> (String, i32) {
    let sub = args.first().map(String::as_str).unwrap_or("");
    if sub != "lint" {
        return (format!("{ASSETS_USAGE}\n"), if sub.is_empty() || sub == "help" || sub == "--help" { 0 } else { 2 });
    }
    let mut dir: Option<String> = None;
    let mut json = false;
    for a in &args[1..] {
        match a.as_str() {
            "--json" => json = true,
            "-h" | "--help" => return (format!("{ASSETS_USAGE}\n"), 0),
            other if other.starts_with("--") => return (format!("error: unknown option {other}\n{ASSETS_USAGE}\n"), 2),
            other => dir = Some(other.to_string()),
        }
    }
    let target = resolve(&[&cwd(), dir.as_deref().unwrap_or(".")]);
    match lint_dir(&target) {
        Ok((ok, lines, data)) => {
            let code = if ok { 0 } else { 1 };
            if json {
                (proto::ok_response("assets lint", Value::Obj(data), &[]), code)
            } else {
                (format!("{}\n", lines.join("\n")), code)
            }
        }
        Err(e) if json => (proto::error_response("assets lint", &e, &[]), e.exit_code()),
        Err(e) => (format!("error: {}\n", e.message()), e.exit_code()),
    }
}

fn lint_dir(dir: &str) -> Result<(bool, Vec<String>, Obj)> {
    let mut errors: Vec<String> = Vec::new();
    let mut warnings: Vec<String> = Vec::new();
    let policy = match assets::read_policy(dir) {
        Ok(v) => v,
        Err(e) => {
            errors.push(e.message().to_string());
            Value::Null
        }
    };
    let idx = assets::index(&Value::Obj(Obj::new()), Some(dir), &Value::Obj(Obj::new()), dir)?;
    let rule_ids: Vec<String> = idx
        .get("rules")
        .as_arr()
        .cloned()
        .unwrap_or_default()
        .iter()
        .map(|r| {
            let p = r.get("path").js_string();
            let rid = assets::rule_id_of(dir, &p);
            let invs = assets::rule_invariants(&p);
            let chars: usize = invs.iter().map(|s| s.chars().count()).sum();
            if invs.len() > 6 || chars > 900 {
                warnings.push(format!("rule {rid}: L0 invariants are long ({} items, {chars} chars); keep <= 5 crisp lines for low-noise Context", invs.len()));
            }
            rid
        })
        .collect();
    let skill_names: Vec<String> = idx.get("skills").as_arr().cloned().unwrap_or_default().iter().map(|s| s.get("name").js_string()).collect();
    let mut template_ids: Vec<String> = Vec::new();
    let tpl_dir = join(&[dir, "templates"]);
    if let Ok(entries) = read_dir(&tpl_dir) {
        for e in entries.into_iter().filter(|e| !e.is_dir && e.name.ends_with(".md")) {
            template_ids.push(e.name.trim_end_matches(".md").to_string());
        }
    }

    if !policy.is_nullish() {
        for r in policy.get("rules").as_arr().cloned().unwrap_or_default() {
            let rid = r.get("id").js_string();
            let req = r.get("require");
            for want in req.get("rules").as_arr().cloned().unwrap_or_default() {
                let w = want.js_string();
                if !rule_ids.contains(&w) {
                    errors.push(format!("policy rule {rid}: require.rules references unknown rule {w:?}"));
                }
            }
            for want in req.get("skills").as_arr().cloned().unwrap_or_default() {
                let w = want.js_string();
                if !skill_names.contains(&w) {
                    errors.push(format!("policy rule {rid}: require.skills references unknown skill {w:?}"));
                }
            }
            if !template_ids.is_empty() {
                if let Some(tpl_map) = req.get("templates").as_obj() {
                    for (art, want) in tpl_map.iter() {
                        let w = want.js_string();
                        let normalized = w.strip_prefix("templates/").unwrap_or(&w).strip_suffix(".md").unwrap_or(&w);
                        if !template_ids.iter().any(|id| id == normalized) {
                            errors.push(format!("policy rule {rid}: require.templates.{art} references unknown template {w:?}"));
                        }
                    }
                }
            }
        }
    } else if !exists(&join(&[dir, "policy.yaml"])) {
        warnings.push("no policy.yaml found in engineering asset directory".into());
    }

    // Also verify sdd/ directories have SKILL.md if present.
    let sdd_dir = join(&[dir, "sdd"]);
    if let Ok(entries) = read_dir(&sdd_dir) {
        for e in entries.into_iter().filter(|e| e.is_dir) {
            if !exists(&join(&[&sdd_dir, &e.name, "SKILL.md"])) {
                errors.push(format!("sdd/{}: missing SKILL.md", e.name));
            }
        }
    }

    let ok = errors.is_empty();
    let mut lines = vec![format!(
        "assets lint ({dir}): {} ({} rules, {} skills, {} error(s), {} warning(s))",
        if ok { "ok" } else { "failed" },
        rule_ids.len(),
        skill_names.len(),
        errors.len(),
        warnings.len()
    )];
    for e in &errors {
        lines.push(format!("  error: {e}"));
    }
    for w in &warnings {
        lines.push(format!("  warning: {w}"));
    }
    let data = Obj::new()
        .with("dir", dir)
        .with("ok", ok)
        .with("rules_count", rule_ids.len() as i64)
        .with("skills_count", skill_names.len() as i64)
        .with("errors", Value::from(errors))
        .with("warnings", Value::from(warnings));
    Ok((ok, lines, data))
}

pub fn run_policy(args: &[String]) -> (String, i32) {
    let sub = args.first().map(String::as_str).unwrap_or("");
    if sub != "explain" {
        return (format!("{POLICY_USAGE}\n"), if sub.is_empty() || sub == "help" || sub == "--help" { 0 } else { 2 });
    }
    let mut paths = Vec::new();
    let mut query: Option<String> = None;
    let mut json = false;
    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "-h" | "--help" => return (format!("{POLICY_USAGE}\n"), 0),
            "--json" => json = true,
            "--paths" => {
                while i + 1 < args.len() && !args[i + 1].starts_with("--") {
                    i += 1;
                    paths.extend(args[i].split(',').map(|s| s.trim().to_string()).filter(|s| !s.is_empty()));
                }
            }
            "--query" => {
                i += 1;
                let Some(v) = args.get(i) else {
                    return (format!("error: --query needs a value\n{POLICY_USAGE}\n"), 2);
                };
                query = Some(v.clone());
            }
            other => return (format!("error: unknown argument {other:?}\n{POLICY_USAGE}\n"), 2),
        }
        i += 1;
    }
    let res: Result<(String, Obj)> = (|| {
        let c = cwd();
        let home = find_repo_root(&c)?.ok_or_else(|| Error::Usage(format!("{c} is not inside a git repository")))?;
        context::execute_raw_with_anchor(&home, &paths, query.as_deref(), false, 4000, false)
    })();
    match res {
        Ok((_, data)) if json => (proto::ok_response("policy explain", Value::Obj(data), &[]), 0),
        Ok((text, _)) => (text, 0),
        Err(e) if json => (proto::error_response("policy explain", &e, &[]), e.exit_code()),
        Err(e) => (format!("error: {}\n", e.message()), e.exit_code()),
    }
}
