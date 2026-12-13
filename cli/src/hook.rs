//! Native zero-dependency host hooks (`nexum hook session-start | pre-tool-use | stop`).
//! Eliminates external Node.js/shell wrappers and deduplicates Context injection per session so
//! high-risk invariants are injected exactly once when first touched (zero context spam).

use std::io::Read;

use crate::anchor;
use crate::context;
use crate::eval;
use crate::repo;
use crate::util::{cwd, find_repo_root, read_text, relative, resolve};
use crate::value::{parse_json, to_json, Obj, Value};

const USAGE: &str = "nexum hook session-start|pre-tool-use|stop [--budget <tokens>] [--session <id>]";

fn read_stdin_json() -> Value {
    let mut buf = String::new();
    let _ = std::io::stdin().read_to_string(&mut buf);
    let trimmed = buf.trim();
    if trimmed.is_empty() {
        return Value::Obj(Obj::new());
    }
    parse_json(trimmed).unwrap_or_else(|_| Value::Obj(Obj::new()))
}

fn sanitize_session(raw: &str) -> String {
    let s: String = raw.chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c } else { '_' }).take(80).collect();
    if s.is_empty() { "default".into() } else { s }
}

fn load_seen_rules(home: &str, session: &str) -> Vec<String> {
    let mut out = Vec::new();
    for path in anchor::hook_state_paths(home, session) {
        if let Ok(t) = read_text(&path) {
            if let Ok(v) = parse_json(&t) {
                if let Some(arr) = v.get("injected_rules").as_arr() {
                    for x in arr {
                        if let Some(s) = x.as_str() {
                            if !out.iter().any(|r| r == s) {
                                out.push(s.to_string());
                            }
                        }
                    }
                }
            }
        }
    }
    out
}

fn save_seen_rules(home: &str, session: &str, rules: &[String]) {
    let body = to_json(&Value::Obj(Obj::new().with("injected_rules", Value::from(rules.to_vec()))));
    anchor::save_hook_state(home, session, &body);
}

pub fn run(args: &[String]) -> (String, i32) {
    let sub = args.first().map(String::as_str).unwrap_or("");
    if sub.is_empty() || sub == "help" || sub == "-h" || sub == "--help" {
        return (format!("{USAGE}\n"), 0);
    }
    let mut budget: usize = if sub == "pre-tool-use" { 800 } else { 1200 };
    let mut session_override: Option<String> = None;
    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "--budget" => {
                i += 1;
                if let Some(v) = args.get(i).and_then(|s| s.parse::<usize>().ok()).filter(|&n| n >= 100) {
                    budget = v;
                }
            }
            "--session" => {
                i += 1;
                session_override = args.get(i).cloned();
            }
            "-h" | "--help" => return (format!("{USAGE}\n"), 0),
            _ => {}
        }
        i += 1;
    }

    let c = cwd();
    let Ok(Some(home)) = find_repo_root(&c) else {
        // Hooks must fail open outside a git repository so they never block the host IDE.
        return (String::new(), 0);
    };

    match sub {
        "session-start" => {
            let input = read_stdin_json();
            let sid = sanitize_session(session_override.as_deref().or_else(|| input.get("session_id").as_str()).unwrap_or("default"));
            let Ok((text, data)) = context::execute_raw(&home, &[], None, true, budget) else {
                return (String::new(), 0);
            };
            let matched: Vec<String> = data
                .get("matched_policies")
                .and_then(Value::as_arr)
                .map(|a| a.iter().map(|m| m.get("rule").js_string()).filter(|s| !s.is_empty()).collect())
                .unwrap_or_default();
            let mut seen = load_seen_rules(&home, &sid);
            for r in &matched {
                if !seen.contains(r) {
                    seen.push(r.clone());
                }
            }
            if !seen.is_empty() {
                save_seen_rules(&home, &sid, &seen);
            }
            (text, 0)
        }
        "pre-tool-use" => {
            let input = read_stdin_json();
            let sid = sanitize_session(session_override.as_deref().or_else(|| input.get("session_id").as_str()).unwrap_or("default"));
            let tool_input = input.get("tool_input");
            let raw_path = tool_input
                .get("file_path")
                .as_str()
                .or_else(|| tool_input.get("path").as_str())
                .or_else(|| input.get("file_path").as_str())
                .or_else(|| input.get("path").as_str());
            let Some(p) = raw_path.filter(|s| !s.trim().is_empty()) else {
                return (String::new(), 0);
            };
            let rel = relative(&home, &resolve(&[&c, p]));
            if rel.starts_with("..") || rel.starts_with(".harness/") {
                return (String::new(), 0);
            }
            let Ok((text, data)) = context::execute_raw(&home, &[rel], None, false, budget) else {
                return (String::new(), 0);
            };
            let matched: Vec<String> = data
                .get("matched_policies")
                .and_then(Value::as_arr)
                .map(|a| a.iter().map(|m| m.get("rule").js_string()).filter(|s| !s.is_empty()).collect())
                .unwrap_or_default();
            if matched.is_empty() {
                return (String::new(), 0);
            }
            let mut seen = load_seen_rules(&home, &sid);
            let new_rules: Vec<String> = matched.into_iter().filter(|r| !seen.contains(r)).collect();
            if new_rules.is_empty() {
                // Already injected for this session — stay completely silent to avoid context spam.
                return (String::new(), 0);
            }
            seen.extend(new_rules);
            save_seen_rules(&home, &sid, &seen);
            (text, 0)
        }
        "stop" => {
            let base = anchor::load(&home).and_then(|a| a.base_commit);
            let changed = repo::changed_files(&home, base.as_deref()).unwrap_or_default();
            if changed.is_empty() {
                return (String::new(), 0);
            }
            let (out, _) = eval::run_eval(&[]);
            (out, 0)
        }
        _ => (format!("error: unknown hook subcommand {sub:?}\n{USAGE}\n"), 2),
    }
}
