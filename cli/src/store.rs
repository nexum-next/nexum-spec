//! `.harness/` task storage: format detection (D2), the per-task lock, atomic writes and the
//! append-only Run event files (D6).

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::sync::Mutex;

use crate::error::{Error, Result};
use crate::repo::HARNESS_DIR;
use crate::util::{cwd, exists, io_err, join, mkdir_p, now_iso, read_dir, read_text, resolve, write_text};
use crate::value::{parse_json, to_json, Obj, Value};
use crate::yaml::{parse_yaml, to_yaml};

pub const TASK_KIND: &str = "nexum.task";
pub const OUTPUT_KIND: &str = "nexum.task-output";

static STATE_DIR_OVERRIDE: Mutex<Option<String>> = Mutex::new(None);

pub fn set_state_dir_override(dir: Option<String>) {
    if let Ok(mut guard) = STATE_DIR_OVERRIDE.lock() {
        *guard = dir;
    }
}

pub fn state_dir_override() -> Option<String> {
    if let Ok(guard) = STATE_DIR_OVERRIDE.lock() {
        if let Some(ref d) = *guard {
            if !d.trim().is_empty() {
                return Some(d.clone());
            }
        }
    }
    std::env::var("NEXUM_SPEC_STATE_DIR")
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .map(|s| resolve(&[&cwd(), &s]))
}

pub fn harness_dir(home: &str) -> String {
    if let Some(dir) = state_dir_override() {
        return dir;
    }
    join(&[home, HARNESS_DIR])
}
pub fn tasks_dir(home: &str) -> String {
    join(&[&harness_dir(home), "tasks"])
}
pub fn task_dir(home: &str, id: &str) -> String {
    join(&[&tasks_dir(home), id])
}
pub fn local_dir(home: &str) -> String {
    join(&[&harness_dir(home), "local"])
}

pub fn valid_task_id(id: &str) -> bool {
    let b = id.as_bytes();
    !b.is_empty()
        && b.len() <= 128
        && b[0].is_ascii_alphanumeric()
        && b.iter().all(|c| c.is_ascii_alphanumeric() || matches!(c, b'.' | b'_' | b'-'))
}

#[derive(Clone, Debug, PartialEq)]
pub enum Format {
    /// input.yaml with kind nexum.task, and its version.
    Nexum(i64),
    /// manifest.json: legacy Harness task, read-only.
    Legacy,
    /// Neither, both, or an unreadable input.yaml.
    Invalid(String),
}

pub fn detect(dir: &str) -> Format {
    let input = join(&[dir, "input.yaml"]);
    let manifest = join(&[dir, "manifest.json"]);
    let (has_input, has_manifest) = (exists(&input), exists(&manifest));
    if has_input && has_manifest {
        return Format::Invalid("both input.yaml and manifest.json are present".into());
    }
    if has_manifest {
        return Format::Legacy;
    }
    if !has_input {
        return Format::Invalid("neither input.yaml (nexum.task) nor manifest.json (legacy Harness task)".into());
    }
    match read_text(&input).ok().and_then(|t| parse_yaml(&t).ok()) {
        Some(v) if v.get("kind").is_str(TASK_KIND) => match v.get("version") {
            Value::Num(n) if *n >= 1.0 && n.fract() == 0.0 => Format::Nexum(*n as i64),
            Value::Undefined | Value::Null => Format::Invalid("input.yaml is missing version".into()),
            other => Format::Invalid(format!("input.yaml has an unsupported version {}", other.js_string())),
        },
        Some(v) if v.get("kind").is_nullish() => Format::Invalid(format!("input.yaml is missing kind (expected {TASK_KIND})")),
        Some(v) => Format::Invalid(format!("input.yaml kind is {}, not {TASK_KIND}", v.get("kind").js_string())),
        None => Format::Invalid("input.yaml cannot be parsed".into()),
    }
}

pub struct TaskEntry {
    pub id: String,
    pub dir: String,
    pub format: Format,
}

pub fn list_tasks(home: &str) -> Result<Vec<TaskEntry>> {
    let d = tasks_dir(home);
    if !exists(&d) {
        return Ok(Vec::new());
    }
    let mut out = Vec::new();
    for e in read_dir(&d).map_err(|e| io_err(e, "scandir", &d))? {
        if !e.is_dir {
            continue;
        }
        let dir = join(&[&d, &e.name]);
        out.push(TaskEntry { format: detect(&dir), id: e.name, dir });
    }
    Ok(out)
}

/// Load a new-format task for reading or writing; legacy and invalid directories are refused.
pub fn open_task(home: &str, id: &str) -> Result<Task> {
    if !valid_task_id(id) {
        return Err(Error::Usage(format!("invalid task_id {id:?}")));
    }
    let dir = task_dir(home, id);
    if !exists(&dir) {
        return Err(Error::NotFound(format!(
            "no task {id} in {home}/.harness/tasks; open the task's home repository (cwd) and try again"
        )));
    }
    match detect(&dir) {
        Format::Nexum(1) => {}
        Format::Nexum(v) => return Err(Error::InvalidTask(format!("task {id} uses input.yaml version {v}; this Core reads version 1"))),
        Format::Legacy => {
            return Err(Error::Legacy(format!("task {id} is a legacy Harness task (manifest.json); it is read-only for Nexum Spec")))
        }
        Format::Invalid(why) => return Err(Error::InvalidTask(format!("task {id}: {why}"))),
    }
    let input_text = read_text(&join(&[&dir, "input.yaml"]))?;
    let input = parse_yaml(&input_text).map_err(|e| Error::InvalidTask(format!("task {id}: input.yaml: {}", e.0)))?;
    let events = read_events(&dir)?;
    Ok(Task { id: id.to_string(), home: home.to_string(), dir, input, input_text, events })
}

pub struct Task {
    pub id: String,
    pub home: String,
    pub dir: String,
    pub input: Value,
    pub input_text: String,
    /// All events of all Runs, in Run order then `seq`.
    pub events: Vec<Value>,
}

pub struct RunInfo {
    pub run_id: String,
    pub started: Value,
    pub finished: Option<Value>,
}

impl RunInfo {
    pub fn status(&self) -> String {
        match &self.finished {
            Some(f) => f.get("data").get("status").js_string(),
            None => "unknown".into(),
        }
    }
}

impl Task {
    pub fn runs(&self) -> Vec<RunInfo> {
        let mut runs: Vec<RunInfo> = Vec::new();
        for e in &self.events {
            let rid = e.get("run_id").js_string();
            match e.get("type").as_str() {
                Some("run.started") => runs.push(RunInfo { run_id: rid, started: e.clone(), finished: None }),
                Some("run.finished") => {
                    if let Some(r) = runs.iter_mut().find(|r| r.run_id == rid) {
                        r.finished = Some(e.clone());
                    }
                }
                _ => {}
            }
        }
        runs
    }

    pub fn open_run(&self, requested: Option<&str>) -> Result<String> {
        let runs = self.runs();
        match requested {
            Some(r) => match runs.iter().find(|x| x.run_id == r) {
                Some(x) if x.finished.is_none() => Ok(r.to_string()),
                Some(_) => Err(Error::Conflict(format!("run {r} is finished; resume the task to open a new Run"))),
                None => Err(Error::NotFound(format!("no run {r} in task {}", self.id))),
            },
            None => match runs.last() {
                Some(x) if x.finished.is_none() => Ok(x.run_id.clone()),
                _ => Err(Error::Conflict(format!("task {} has no open Run; call resume first", self.id))),
            },
        }
    }

    /// The engineering reference in effect: the latest Run's, else the input's.
    pub fn engineering(&self) -> Value {
        self.runs().last().map(|r| r.started.get("data").get("engineering").clone()).unwrap_or_else(|| self.input.get("engineering").clone())
    }

    pub fn sdd(&self) -> Value {
        self.events
            .iter()
            .rev()
            .find(|e| e.get("type").is_str("sdd.selected"))
            .map(|e| e.get("data").clone())
            .unwrap_or_else(|| self.input.get("sdd").clone())
    }

    pub fn repo_ids(&self) -> Vec<String> {
        self.input.get("repositories").as_arr().map(|a| a.iter().map(|r| r.get("id").js_string()).collect()).unwrap_or_default()
    }
}

fn read_events(dir: &str) -> Result<Vec<Value>> {
    let runs_dir = join(&[dir, "runs"]);
    if !exists(&runs_dir) {
        return Ok(Vec::new());
    }
    let mut runs: Vec<(String, String, Vec<Value>)> = Vec::new();
    for e in read_dir(&runs_dir).map_err(|e| io_err(e, "scandir", &runs_dir))? {
        if e.is_dir || !e.name.ends_with(".jsonl") {
            continue;
        }
        let p = join(&[&runs_dir, &e.name]);
        let text = read_text(&p)?;
        let mut evs = Vec::new();
        for (i, line) in text.split('\n').enumerate() {
            if line.trim().is_empty() {
                continue;
            }
            let v = parse_json(line).map_err(|m| Error::InvalidTask(format!("runs/{}:{}: {m}", e.name, i + 1)))?;
            evs.push(v);
        }
        evs.sort_by(|a, b| a.get("seq").to_number().partial_cmp(&b.get("seq").to_number()).unwrap_or(std::cmp::Ordering::Equal));
        let started = evs.iter().find(|x| x.get("type").is_str("run.started")).map(|x| x.get("timestamp").js_string()).unwrap_or_default();
        runs.push((started, e.name.clone(), evs));
    }
    runs.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.cmp(&b.1)));
    Ok(runs.into_iter().flat_map(|r| r.2).collect())
}

/// Write via a temporary file in the same directory, then rename.
pub fn write_atomic(path: &str, text: &str) -> Result<()> {
    let dir = crate::util::dirname(path);
    mkdir_p(&dir).map_err(|e| io_err(e, "mkdir", &dir))?;
    let tmp = join(&[&dir, &format!(".{}.tmp-{}", crate::util::basename(path), std::process::id())]);
    {
        let mut f = fs::File::create(&tmp).map_err(|e| io_err(e, "open", &tmp))?;
        f.write_all(text.as_bytes()).map_err(|e| io_err(e, "write", &tmp))?;
        f.sync_all().map_err(|e| io_err(e, "fsync", &tmp))?;
    }
    fs::rename(&tmp, path).map_err(|e| io_err(e, "rename", path))
}

pub fn write_yaml(path: &str, v: &Value) -> Result<()> {
    write_atomic(path, &to_yaml(v))
}

/// Make sure `.harness/.gitignore` ignores the machine-local state.
/// When `--state-dir` / `NEXUM_SPEC_STATE_DIR` redirects state outside the repository,
/// never write a `.gitignore` into the business repository.
pub fn ensure_gitignore(home: &str) -> Result<bool> {
    if state_dir_override().is_some() {
        return Ok(false);
    }
    let p = join(&[&harness_dir(home), ".gitignore"]);
    let cur = if exists(&p) { read_text(&p)? } else { String::new() };
    if cur.lines().any(|l| l.trim() == "/local/") {
        return Ok(false);
    }
    let base = if !cur.is_empty() && !cur.ends_with('\n') { format!("{cur}\n") } else { cur };
    write_text(&p, &format!("{base}/local/\n"))?;
    Ok(true)
}

// ---- lock ----------------------------------------------------------------------------------------

pub struct Lock {
    path: String,
}

impl Drop for Lock {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.path);
    }
}

fn process_alive(pid: u32) -> bool {
    #[cfg(unix)]
    {
        let r = unsafe { libc::kill(pid as i32, 0) };
        r == 0 || std::io::Error::last_os_error().raw_os_error() == Some(libc::EPERM)
    }
    #[cfg(not(unix))]
    {
        let _ = pid;
        true
    }
}

/// Exclusive file lock published atomically via a temporary file + hard_link so another process
/// never observes a 0-byte lock file while PID is being written. A lock left by a process that
/// no longer exists (or older than 10 minutes where liveness cannot be checked) is taken over.
pub fn acquire_lock(path: &str, label: &str) -> Result<Lock> {
    let dir = crate::util::dirname(path);
    mkdir_p(&dir).map_err(|e| io_err(e, "mkdir", &dir))?;
    let tmp = join(&[&dir, &format!(".{}.tmp-{}-{}", crate::util::basename(path), std::process::id(), crate::ids::uuid7())]);
    {
        let mut f = fs::File::create(&tmp).map_err(|e| io_err(e, "open", &tmp))?;
        let _ = writeln!(f, "{} {}", std::process::id(), now_iso());
        let _ = f.sync_all();
    }
    for _ in 0..2 {
        match fs::hard_link(&tmp, path) {
            Ok(()) => {
                let _ = fs::remove_file(&tmp);
                return Ok(Lock { path: path.to_string() });
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                let text = fs::read_to_string(path).unwrap_or_default();
                let pid: u32 = text.split_whitespace().next().and_then(|p| p.parse().ok()).unwrap_or(0);
                let age = fs::metadata(path).and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok()).map(|d| d.as_secs()).unwrap_or(0);
                let stale = (pid == 0 && age >= 5) || (pid > 0 && cfg!(unix) && !process_alive(pid)) || (!cfg!(unix) && age > 600);
                if stale {
                    let _ = fs::remove_file(path);
                    continue;
                }
                let _ = fs::remove_file(&tmp);
                return Err(Error::Locked(format!("{label} is being written by process {pid}; try again when it finishes")));
            }
            Err(_) => {
                // Fallback for filesystems without hard_link support.
                let _ = fs::remove_file(&tmp);
                match OpenOptions::new().write(true).create_new(true).open(path) {
                    Ok(mut f) => {
                        let _ = writeln!(f, "{} {}", std::process::id(), now_iso());
                        let _ = f.sync_all();
                        return Ok(Lock { path: path.to_string() });
                    }
                    Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                        let text = fs::read_to_string(path).unwrap_or_default();
                        let pid: u32 = text.split_whitespace().next().and_then(|p| p.parse().ok()).unwrap_or(0);
                        let age = fs::metadata(path).and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok()).map(|d| d.as_secs()).unwrap_or(0);
                        let stale = (pid == 0 && age >= 5) || (pid > 0 && cfg!(unix) && !process_alive(pid)) || (!cfg!(unix) && age > 600);
                        if stale {
                            let _ = fs::remove_file(path);
                            continue;
                        }
                        return Err(Error::Locked(format!("{label} is being written by process {pid}; try again when it finishes")));
                    }
                    Err(e) => return Err(io_err(e, "open", path)),
                }
            }
        }
    }
    let _ = fs::remove_file(&tmp);
    Err(Error::Locked(format!("{label}: could not take the lock {path}")))
}

/// Exclusive per-task write lock in `.harness/local/locks/`.
pub fn lock_task(home: &str, id: &str) -> Result<Lock> {
    let dir = join(&[&local_dir(home), "locks"]);
    mkdir_p(&dir).map_err(|e| io_err(e, "mkdir", &dir))?;
    ensure_gitignore(home)?;
    let path = join(&[&dir, &format!("{id}.lock")]);
    acquire_lock(&path, &format!("task {id}"))
}

// ---- events ------------------------------------------------------------------------------------

pub fn run_path(task_dir: &str, run_id: &str) -> String {
    join(&[task_dir, "runs", &format!("{run_id}.jsonl")])
}

/// Append one event line to a Run (caller holds the lock). Returns the event.
pub fn append_event(task: &mut Task, run_id: &str, ty: &str, source: &str, data: Value) -> Result<Value> {
    let seq = task.events.iter().filter(|e| e.get("run_id").is_str(run_id)).count() + 1;
    let ev = Value::Obj(
        Obj::new()
            .with("version", 1i64)
            .with("event_id", crate::ids::event_id())
            .with("task_id", task.id.as_str())
            .with("run_id", run_id)
            .with("seq", seq)
            .with("type", ty)
            .with("timestamp", now_iso())
            .with("source", source)
            .with("data", data),
    );
    let p = run_path(&task.dir, run_id);
    let d = crate::util::dirname(&p);
    mkdir_p(&d).map_err(|e| io_err(e, "mkdir", &d))?;
    let mut line = to_json_line(&ev);
    line.push('\n');
    let mut f = OpenOptions::new().create(true).append(true).open(&p).map_err(|e| io_err(e, "open", &p))?;
    f.write_all(line.as_bytes()).map_err(|e| io_err(e, "write", &p))?;
    f.sync_all().map_err(|e| io_err(e, "fsync", &p))?;
    task.events.push(ev.clone());
    Ok(ev)
}

/// Compact single-line JSON.
pub fn to_json_line(v: &Value) -> String {
    compact(v)
}

fn compact(v: &Value) -> String {
    match v {
        Value::Arr(a) => format!("[{}]", a.iter().map(compact).collect::<Vec<_>>().join(",")),
        Value::Obj(o) => format!(
            "{{{}}}",
            o.iter()
                .filter(|(_, x)| !x.is_undefined())
                .map(|(k, x)| format!("{}:{}", crate::value::quote_json(k), compact(x)))
                .collect::<Vec<_>>()
                .join(",")
        ),
        other => to_json(other),
    }
}

pub fn evidence_ref(ev: &Value) -> String {
    format!("runs/{}.jsonl#{}", ev.get("run_id").js_string(), ev.get("event_id").js_string())
}
