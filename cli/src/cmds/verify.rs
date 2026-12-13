#![allow(unused_imports)]
use super::*;
use crate::assets::Assets;
use crate::repo::HARNESS_DIR;
use crate::util::{io_err, mkdir_p, now_iso, read_text};
use crate::value::strict_eq;
use std::io::Read;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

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

pub(super) fn task_tree_ignore(task: &Task) -> Vec<String> {
    let mut out: Vec<String> = vec![".harness/specs/**".into(), "docs/superpowers/**".into()];
    let Ok(policy) = task_policy(task) else {
        return out;
    };
    let matched: Vec<String> = task
        .events
        .iter()
        .filter(|e| e.get("type").is_str("policy.matched"))
        .map(|e| e.get("data").get("rule").js_string())
        .collect();
    if !matched.is_empty() {
        for g in assets::tree_ignore_for_rules(&policy, &matched) {
            if !out.contains(&g) {
                out.push(g);
            }
        }
    }
    out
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
            let base = base_commit(&task, &rid);
            let started = Instant::now();
            let (passed, out_text) = assets::run_probe(pr, &root, base.as_deref())?;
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

pub(super) fn aggregate(results: Vec<String>) -> &'static str {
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

