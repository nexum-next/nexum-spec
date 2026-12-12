#![allow(unused_imports)]
use super::*;
use crate::assets::Assets;
use crate::repo::HARNESS_DIR;
use crate::util::{io_err, mkdir_p, now_iso, read_text};
use crate::value::strict_eq;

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
