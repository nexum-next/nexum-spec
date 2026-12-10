use std::io::Read;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use crate::config::*;
use crate::error::{guard, usage, Error, Result};
use crate::spec::{missing_sections, parse_acceptance_criteria, parse_sections, parse_verification_map, required_sections};
use crate::task::*;
use crate::util::*;
use crate::value::{strict_eq, to_json, utf16_value, Map, Obj, Value};

const HELP: &str = "nexum (internal tool of the nexum-spec plugin)

  setup [--write] [--name N]            detect commands, write .nexum/project.yaml, managed block, .gitignore
  packs sync [--update] | packs status  check out team packs at locked commits, install pack skills
  resolve [--paths a,b] [--profile p] [--override k=v]
                                        policy floor + effective knobs for planned paths
  new --title T [--slug s] [--profile p] [--paths a,b] [--route new|update] [--reason R]
      [--source-type chat|issue|doc] [--source-ref R] [--practices builtin|superpowers] [--override k=v]
  tasks [--all]                         list tasks and their state
  candidate                             print the current verification candidate without running checks
  profile <task> <profile> --reason R   raise a task's profile in place (no downgrade)
  approve <task> --by NAME [--note N]   record human approval bound to current spec/plan digests
  status <task> <status> [--reason R] [--by NAME]
  standards list [--paths a,b] [--query words] | standards inject <task> <id...> | standards index
  verify <task> [--only cmd1,cmd2]      run commands, trace ACs, re-check policy on the real diff, write evidence
  verify <task> --manual AC-02 --note \"what was checked\" --by NAME
  check [<task>]                        validate config, packs, contracts, approvals and evidence (CI-friendly)

Global: --json for machine output, --root DIR to override the repository root.";

type Flags = Map<Value>;

struct Io<'a> {
    flags: &'a Flags,
    out: &'a mut String,
}

impl Io<'_> {
    fn flag(&self, k: &str) -> &Value {
        self.flags.get(k).unwrap_or(&crate::value::UNDEFINED)
    }
    /// `flags.k && flags.k !== true ? flags.k : null`
    fn flag_value(&self, k: &str) -> Option<Value> {
        let v = self.flag(k);
        if v.truthy() && !matches!(v, Value::Bool(true)) {
            Some(v.clone())
        } else {
            None
        }
    }
    fn emit(&mut self, human: &str, data: Value) {
        if self.flag("json").truthy() {
            self.out.push_str(&to_json(&data));
            self.out.push('\n');
        } else {
            self.out.push_str(human.trim_end_matches('\n'));
            self.out.push('\n');
        }
    }
}

fn parse_overrides(flags: &Flags) -> Result<Obj> {
    let mut o = Obj::new();
    let v = flags.get("override").cloned().unwrap_or(Value::Undefined).or(Value::Arr(vec![]));
    for kv in v.concat_list() {
        if matches!(kv, Value::Bool(true)) {
            continue;
        }
        let s = kv.js_string();
        let mut parts = s.split('=');
        let k = parts.next().unwrap_or("");
        let val = parts.next().unwrap_or("");
        if k.is_empty() || val.is_empty() {
            return usage(format!("--override expects knob=value, got {s}"));
        }
        o.set(js_trim(k), Value::from(js_trim(val)));
    }
    Ok(o)
}

fn fmt_knobs(k: &Value) -> String {
    k.entries().iter().map(|(a, b)| format!("{a}={}", b.js_string())).collect::<Vec<_>>().join(" ")
}

fn format_candidate(s: &Value) -> String {
    let head = s.get("head");
    format!(
        "{}{} {}",
        if head.truthy() { head.js_string() } else { "no-commit".into() },
        if s.get("dirty").truthy() { "+dirty" } else { "" },
        s.get("worktree_digest").js_string()
    )
}

/// `tpl.replace(/\{\{(\w+)\}\}/g, (_, k) => vars[k] ?? '')`
fn render(tpl: &str, vars: &[(&str, String)]) -> String {
    let mut out = String::new();
    let mut rest = tpl;
    while let Some(start) = rest.find("{{") {
        let after = &rest[start + 2..];
        let name_len = after.bytes().take_while(|b| b.is_ascii_alphanumeric() || *b == b'_').count();
        if name_len > 0 && after[name_len..].starts_with("}}") {
            out.push_str(&rest[..start]);
            let name = &after[..name_len];
            if let Some((_, v)) = vars.iter().find(|(k, _)| *k == name) {
                out.push_str(v);
            }
            rest = &after[name_len + 2..];
        } else {
            out.push_str(&rest[..start + 1]);
            rest = &rest[start + 1..];
        }
    }
    out.push_str(rest);
    out
}

fn template(name: &str) -> Result<String> {
    read_text(&join(&[&plugin_root()?, "templates", name]))
}

fn require_git(root: &str) -> Result<()> {
    if find_repo_root(root)?.is_none() {
        return usage(format!("{root} is not a git repository; Nexum Spec needs git to bind evidence to code."));
    }
    Ok(())
}

fn policy_summaries(matched: &[Policy]) -> Value {
    Value::Arr(matched.iter().map(|p| p.summary()).collect())
}

// ---------------------------------------------------------------------------
// setup

struct Cmd {
    id: String,
    run: String,
    required: bool,
}

fn detect_commands(root: &str) -> Result<Vec<Cmd>> {
    let mut cmds: Vec<Cmd> = Vec::new();
    fn add(cmds: &mut Vec<Cmd>, id: &str, run: &str, required: bool) {
        if !cmds.iter().any(|c| c.id == id) {
            cmds.push(Cmd { id: id.into(), run: run.into(), required });
        }
    }
    let has = |f: &str| exists(&join(&[root, f]));
    let pkg_path = join(&[root, "package.json"]);
    if exists(&pkg_path) {
        let mut pm = "npm";
        if has("pnpm-lock.yaml") {
            pm = "pnpm";
        } else if has("yarn.lock") {
            pm = "yarn";
        } else if has("bun.lockb") || has("bun.lock") {
            pm = "bun";
        }
        let pkg = read_json(&pkg_path)?;
        let scripts = pkg.p("scripts")?.or(Value::Obj(Obj::new()));
        for s in ["lint", "typecheck", "test", "build"] {
            let v = scripts.get(s);
            if v.truthy() && !v.js_string().contains("no test specified") {
                let run = if s == "test" && pm == "npm" {
                    "npm test".to_string()
                } else if pm == "npm" {
                    format!("npm run {s}")
                } else {
                    format!("{pm} {s}")
                };
                add(&mut cmds, s, &run, s != "build");
            }
        }
    }
    if has("go.mod") {
        add(&mut cmds, "vet", "go vet ./...", true);
        add(&mut cmds, "test", "go test ./...", true);
    }
    if has("Cargo.toml") {
        add(&mut cmds, "test", "cargo test", true);
        add(&mut cmds, "lint", "cargo clippy -- -D warnings", false);
    }
    if has("pyproject.toml") || has("pytest.ini") {
        add(&mut cmds, "test", "python -m pytest -q", true);
    }
    if has("pom.xml") {
        add(&mut cmds, "test", "mvn -q test", true);
    }
    if has("build.gradle") || has("build.gradle.kts") {
        add(&mut cmds, "test", if has("gradlew") { "./gradlew test" } else { "gradle test" }, true);
    }
    if cmds.is_empty() && has("Makefile") {
        let mk = read_text(&join(&[root, "Makefile"]))?;
        for t in ["lint", "test"] {
            if line_starts(&mk).iter().any(|&i| mk[i..].starts_with(&format!("{t}:"))) {
                add(&mut cmds, t, &format!("make {t}"), true);
            }
        }
    }
    Ok(cmds)
}

/// Byte offsets where `^` matches with the /m flag (start, and after any line terminator).
fn line_starts(s: &str) -> Vec<usize> {
    let mut v = vec![0];
    for (i, c) in s.char_indices() {
        if is_lt(c) {
            v.push(i + c.len_utf8());
        }
    }
    v
}

/// Quote a scalar for project.yaml unless it is plain and unambiguous.
fn yaml_str(v: &Value) -> String {
    let s = v.js_string();
    let plain = !s.is_empty() && s.chars().all(|c| c.is_ascii_alphanumeric() || "_./@:+-".contains(c));
    let special = ["true", "false", "null", "~"].iter().any(|p| s.starts_with(p)) || s.starts_with(|c: char| c.is_ascii_digit());
    if plain && !special {
        s
    } else {
        to_json(v)
    }
}

fn managed_block(ctx: Option<&Ctx>) -> Result<String> {
    let rules = match ctx {
        Some(c) => load_rules(c)?,
        None => Vec::new(),
    };
    let lines: Vec<String> = if rules.is_empty() {
        Vec::new()
    } else {
        let root = &ctx.unwrap().root;
        let mut l = vec![String::new(), "**必须遵守的规则**（开始任务前阅读；与本文件冲突时以更严格者为准）：".to_string()];
        l.extend(rules.iter().map(|r| format!("- `{}`", relative(root, &r.path))));
        l
    };
    let rendered = render(&template("managed-block.md")?, &[("rules", lines.join("\n"))]);
    Ok(format!("{}\n", js_trim_end(&rendered)))
}

const BEGIN: &str = "<!-- nexum-spec:begin -->";
const END: &str = "<!-- nexum-spec:end -->";

/// Span of `/<!-- nexum-spec:begin -->[\s\S]*?<!-- nexum-spec:end -->\n?/` in `text`.
fn block_span(text: &str) -> Option<(usize, usize)> {
    let start = text.find(BEGIN)?;
    let end_rel = text[start + BEGIN.len()..].find(END)?;
    let mut end = start + BEGIN.len() + end_rel + END.len();
    if text[end..].starts_with('\n') {
        end += 1;
    }
    Some((start, end))
}

fn upsert_block(text: &str, block: &str) -> String {
    if let Some((s, e)) = block_span(text) {
        let rep = expand_replacement(block, &text[s..e], &text[..s], &text[e..]);
        return format!("{}{}{}", &text[..s], rep, &text[e..]);
    }
    let t = js_trim_end(text);
    if t.is_empty() {
        block.to_string()
    } else {
        format!("{t}\n\n{block}")
    }
}

fn imports_agents(text: &str) -> bool {
    // /^\s*@(\.\/)?AGENTS\.md\s*$/m
    text.split(is_lt).any(|l| matches!(js_trim(l), "@AGENTS.md" | "@./AGENTS.md"))
}

fn remove_block(text: &str) -> String {
    match block_span(text) {
        Some((s, e)) => {
            let s = text[..s].trim_end_matches('\n').len();
            let replaced = format!("{}\n{}", &text[..s], &text[e..]);
            let trimmed = replaced.trim_end_matches('\n');
            if trimmed.len() < replaced.len() {
                format!("{trimmed}\n")
            } else {
                replaced
            }
        }
        None => text.to_string(),
    }
}

const GITIGNORE_LINES: [&str; 3] = [".nexum/packs/", ".claude/skills/nexum-pack--*/", ".agents/skills/nexum-pack--*/"];

fn cmd_setup(root: &str, io: &mut Io) -> Result<i32> {
    let mut changes: Vec<Value> = Vec::new();
    let project_path = join(&[root, NEXUM_DIR, "project.yaml"]);
    let mut project_text: Option<String> = None;
    if !exists(&project_path) {
        let cmds = detect_commands(root)?;
        let name = io.flag("name").or(Value::from(basename(root)));
        let commands_yaml = if cmds.is_empty() {
            "  []  # no build/test commands detected; add them, e.g.\n  # - id: test\n  #   run: npm test\n  #   required: true".to_string()
        } else {
            cmds.iter()
                .map(|c| format!("  - id: {}\n    run: {}\n    required: {}", c.id, yaml_str(&Value::from(c.run.as_str())), c.required))
                .collect::<Vec<_>>()
                .join("\n")
        };
        let rendered = render(&template("project.yaml")?, &[("name", yaml_str(&name)), ("commands", commands_yaml)]);
        project_text = Some(rendered.replacen("commands:\n  []", "commands: []", 1));
        let detected: Vec<Value> = cmds
            .iter()
            .map(|c| Value::Obj(Obj::new().with("id", c.id.as_str()).with("run", c.run.as_str()).with("required", c.required)))
            .collect();
        changes.push(Value::Obj(
            Obj::new()
                .with("file", relative(root, &project_path))
                .with("action", "create")
                .with("detected_commands", Value::Arr(detected)),
        ));
    } else {
        changes.push(Value::Obj(Obj::new().with("file", relative(root, &project_path)).with("action", "keep")));
    }

    let ctx = if project_text.is_none() { load_context(root).ok() } else { None };
    let block = managed_block(ctx.as_ref())?;
    let instruction_files = ["AGENTS.md", "CLAUDE.md"];
    let mut new_texts: Vec<(String, String)> = Vec::new();
    for f in instruction_files {
        let p = join(&[root, f]);
        let before = if exists(&p) { read_text(&p)? } else { String::new() };
        // CLAUDE.md that imports AGENTS.md already gets the block from there; writing it twice
        // would load the same instructions twice.
        if f == "CLAUDE.md" && imports_agents(&before) {
            let after = remove_block(&before);
            let action = if before == after { "keep" } else { "remove-managed-block" };
            new_texts.push((f.into(), after));
            changes.push(Value::Obj(Obj::new().with("file", f).with("action", action).with("note", "imports AGENTS.md")));
            continue;
        }
        let after = upsert_block(&before, &block);
        let action = if before == after {
            "keep"
        } else if !before.is_empty() {
            "update-managed-block"
        } else {
            "create"
        };
        new_texts.push((f.into(), after));
        changes.push(Value::Obj(Obj::new().with("file", f).with("action", action)));
    }
    let gi_path = join(&[root, ".gitignore"]);
    let gi = if exists(&gi_path) { read_text(&gi_path)? } else { String::new() };
    let gi_lines: Vec<&str> = gi.split('\n').collect();
    let missing: Vec<String> = GITIGNORE_LINES.iter().filter(|l| !gi_lines.contains(l)).map(|s| s.to_string()).collect();
    if !missing.is_empty() {
        changes.push(Value::Obj(Obj::new().with("file", ".gitignore").with("action", "append").with("lines", Value::from(missing.clone()))));
    }

    let write = io.flag("write").truthy();
    if write {
        if let Some(t) = &project_text {
            write_text(&project_path, t)?;
        }
        for (f, t) in &new_texts {
            write_text(&join(&[root, f]), t)?;
        }
        if !missing.is_empty() {
            let base = if !gi.is_empty() && !gi.ends_with('\n') { format!("{gi}\n") } else { gi.clone() };
            write_text(&gi_path, &format!("{base}# nexum-spec\n{}\n", missing.join("\n")))?;
        }
    }
    let mut human = vec![if write {
        "Applied:".to_string()
    } else {
        "Planned changes (dry run; re-run with --write after the user agrees):".to_string()
    }];
    for c in &changes {
        let mut line = format!("  {} {}", pad_end(&c.get("action").js_string(), 20), c.get("file").js_string());
        if let Value::Arr(d) = c.get("detected_commands") {
            let list = d
                .iter()
                .map(|x| format!("{}={}", x.get("id").js_string(), x.get("run").js_string()))
                .collect::<Vec<_>>()
                .join("; ");
            line.push_str(&format!("  (commands: {})", if list.is_empty() { "none detected".into() } else { list }));
        }
        if let Value::Arr(l) = c.get("lines") {
            line.push_str(&format!("  ({})", l.iter().map(|x| x.js_string()).collect::<Vec<_>>().join(", ")));
        }
        if c.get("note").truthy() {
            line.push_str(&format!("  ({})", c.get("note").js_string()));
        }
        human.push(line);
    }
    if write && changes.iter().any(|c| !c.get("action").is_str("keep")) {
        human.push("next: commit these files before the first task, so they are not reported as task changes".into());
    }
    let data = Obj::new().with("written", write).with("changes", Value::Arr(changes)).with("managed_block", block);
    io.emit(&human.join("\n"), Value::Obj(data));
    Ok(0)
}

// ---------------------------------------------------------------------------
// packs

fn is_local_source(s: &str) -> bool {
    s.starts_with("./") || s.starts_with("../") || s.starts_with('/') || s.starts_with("~/") || s.starts_with("file:")
}

/// Digest of a checked-out pack without git: sorted (localeCompare) walk, `.git` skipped.
pub fn tree_digest(dir: &str) -> Result<String> {
    fn walk(base: &str, d: &str, buf: &mut Vec<u8>) -> Result<()> {
        let mut entries = read_dir(d).map_err(|e| io_err(e, "scandir", d))?;
        entries.sort_by(|a, b| locale_compare(&a.name, &b.name));
        for e in entries {
            if e.name == ".git" {
                continue;
            }
            let p = join(&[d, &e.name]);
            if e.is_dir {
                walk(base, &p, buf)?;
            } else {
                buf.extend_from_slice(relative(base, &p).as_bytes());
                buf.push(0);
                buf.extend_from_slice(&read_bytes(&p)?);
            }
        }
        Ok(())
    }
    let mut buf = Vec::new();
    walk(dir, dir, &mut buf)?;
    Ok(sha256(&buf))
}

const SKILL_HOSTS: [&str; 2] = [".claude/skills", ".agents/skills"];

/// `text.replace(/^name:\s*(.+)$/m, (_, n) => `name: ${packId}-${n.trim()}`)`
fn rename_skill(text: &str, pack_id: &str) -> String {
    for start in line_starts(text) {
        if !text[start..].starts_with("name:") {
            continue;
        }
        let after = start + "name:".len();
        let chars: Vec<(usize, char)> = text[after..].char_indices().map(|(i, c)| (after + i, c)).collect();
        let ws = chars.iter().take_while(|(_, c)| is_ws(*c)).count();
        for k in (0..=ws).rev() {
            match chars.get(k) {
                Some((pos, c)) if !is_lt(*c) => {
                    let end = chars[k..].iter().find(|(_, c)| is_lt(*c)).map(|(i, _)| *i).unwrap_or(text.len());
                    let n = &text[*pos..end];
                    return format!("{}name: {pack_id}-{}{}", &text[..start], js_trim(n), &text[end..]);
                }
                _ => continue,
            }
        }
    }
    text.to_string()
}

struct Installed {
    installed: Vec<String>,
    blocked: Vec<String>,
}

/// Installs a pack's skills for every host. A host directory that cannot be written (Codex's
/// workspace-write sandbox protects .agents/) is skipped and reported, not fatal.
fn install_pack_skills(root: &str, pack_id: &str, dest: &str) -> Result<Installed> {
    let mut installed = Vec::new();
    let mut blocked: Vec<String> = Vec::new();
    let skills_dir = join(&[dest, "skills"]);
    fn attempt(blocked: &mut Vec<String>, host: &str, f: impl FnOnce() -> std::io::Result<()>) -> Result<()> {
        if blocked.iter().any(|h| h == host) {
            return Ok(());
        }
        match f() {
            Ok(()) => Ok(()),
            Err(e) if is_denied(&e) => {
                blocked.push(host.to_string());
                Ok(())
            }
            Err(e) => Err(Error::Other(e.to_string())),
        }
    }
    let prefix = format!("nexum-pack--{pack_id}--");
    for host in SKILL_HOSTS {
        let base = join(&[root, host]);
        if !exists(&base) {
            continue;
        }
        attempt(&mut blocked, host, || {
            for e in read_dir(&base)? {
                if e.name.starts_with(&prefix) {
                    rm_rf(&join(&[&base, &e.name]))?;
                }
            }
            Ok(())
        })?;
    }
    if exists(&skills_dir) {
        for e in read_dir(&skills_dir).map_err(|e| io_err(e, "scandir", &skills_dir))? {
            if !e.is_dir || !exists(&join(&[&skills_dir, &e.name, "SKILL.md"])) {
                continue;
            }
            let name = format!("{prefix}{}", e.name);
            for host in SKILL_HOSTS {
                attempt(&mut blocked, host, || {
                    let target = join(&[root, host, &name]);
                    cp_r(&join(&[&skills_dir, &e.name]), &target)?;
                    let sp = join(&[&target, "SKILL.md"]);
                    let text = String::from_utf8_lossy(&std::fs::read(&sp)?).into_owned();
                    std::fs::write(&sp, rename_skill(&text, pack_id))
                })?;
            }
            installed.push(format!("{pack_id}-{}", e.name));
        }
    }
    Ok(Installed { installed, blocked })
}

fn cmd_packs(root: &str, sub: &str, io: &mut Io) -> Result<i32> {
    let project = match load_project(root)? {
        Some(p) => p,
        None => return usage("no .nexum/project.yaml; run setup first"),
    };
    let lock_path = join(&[root, NEXUM_DIR, "packs.lock.json"]);
    let mut lock = load_packs_lock(root)?;
    let mut report: Vec<Value> = Vec::new();
    let refs = project.get("packs").or(Value::Arr(vec![])).iter_items("project.packs")?;
    for r in &refs {
        if !r.get("id").truthy() || !r.get("source").truthy() {
            return usage("each pack needs id and source");
        }
        let id = r.get("id").clone();
        let rid = id.js_string();
        let dest = join(&[root, NEXUM_DIR, "packs", &rid]);
        let locked = lock.p("packs")?.get(&id.key()).clone();
        let ref_v = r.get("ref").or(Value::Null);
        let locked_ref = || locked.get("ref").or(Value::Null);
        if sub == "status" {
            let present = exists(&join(&[&dest, "nexum-pack.yaml"]));
            let actual = if present {
                if exists(&join(&[&dest, ".git"])) {
                    Value::from(js_trim(&git_out(&dest, &["rev-parse", "HEAD"])?).to_string())
                } else {
                    Value::from(format!("local:{}", tree_digest(&dest)?))
                }
            } else {
                Value::Null
            };
            let ok = locked.truthy() && present && strict_eq(&actual, locked.get("commit")) && strict_eq(&locked_ref(), &ref_v);
            report.push(Value::Obj(
                Obj::new()
                    .with("id", id.clone())
                    .with("ref", ref_v.clone())
                    .with("locked", if locked.truthy() { locked.get("commit").clone() } else { Value::Null })
                    .with("actual", actual)
                    .with("ok", ok),
            ));
            continue;
        }
        if sub != "sync" {
            return usage("usage: packs sync [--update] | packs status");
        }
        let source = r.get("source").js_string();
        let src = if is_local_source(&source) {
            let home = std::env::var("HOME").unwrap_or_else(|_| "undefined".into());
            let s = source.strip_prefix("file:").unwrap_or(&source);
            let s = match s.strip_prefix("~/") {
                Some(rest) => format!("{home}/{rest}"),
                None => s.to_string(),
            };
            resolve(&[root, &s])
        } else {
            source.clone()
        };
        let src_is_git = !is_local_source(&source) || exists(&join(&[&src, ".git"]));
        let commit: String;
        if src_is_git {
            if !exists(&join(&[&dest, ".git"])) {
                rm_rf(&dest).map_err(|e| io_err(e, "rm", &dest))?;
                let parent = dirname(&dest);
                mkdir_p(&parent).map_err(|e| io_err(e, "mkdir", &parent))?;
                let out = Command::new("git").args(["clone", "--quiet", &src, &dest]).stdin(Stdio::null()).output();
                let ok = matches!(&out, Ok(o) if o.status.success());
                if !ok {
                    let stderr = out.map(|o| String::from_utf8_lossy(&o.stderr).into_owned()).unwrap_or_default();
                    return usage(format!("cannot clone pack {rid} from {source}: {}", js_trim(&stderr)));
                }
            } else {
                git_out(&dest, &["fetch", "--quiet", "--tags", "--force", "origin"])?;
            }
            let ref_changed = !locked.truthy() || !strict_eq(&locked_ref(), &ref_v);
            let target = if locked.truthy() && !io.flag("update").truthy() && !ref_changed {
                locked.get("commit").js_string()
            } else {
                let want = r.get("ref").or(Value::from("HEAD")).js_string();
                let a = git(&dest, &["rev-parse", "--verify", "-q", &format!("origin/{want}^{{commit}}")], true)?.filter(|s| !s.is_empty());
                let found = match a {
                    Some(x) => Some(x),
                    None => git(&dest, &["rev-parse", "--verify", "-q", &format!("{want}^{{commit}}")], true)?.filter(|s| !s.is_empty()),
                };
                let t = js_trim(&found.unwrap_or_default()).to_string();
                if t.is_empty() {
                    return usage(format!("pack {rid}: ref \"{want}\" not found in {source}"));
                }
                t
            };
            git_out(&dest, &["checkout", "--quiet", "--detach", &target])?;
            commit = target;
        } else {
            rm_rf(&dest).map_err(|e| io_err(e, "rm", &dest))?;
            cp_r(&src, &dest).map_err(|e| io_err(e, "lstat", &src))?;
            commit = format!("local:{}", tree_digest(&dest)?);
        }
        let manifest = load_yaml_file(&join(&[&dest, "nexum-pack.yaml"]))?;
        if !manifest.truthy() || !strict_eq(manifest.get("id"), &id) {
            return usage(format!("pack {rid}: nexum-pack.yaml missing or id mismatch"));
        }
        let inst = install_pack_skills(root, &rid, &dest)?;
        let version = manifest.get("version").or(Value::Null);
        let entry = Obj::new()
            .with("source", r.get("source").clone())
            .with("ref", ref_v.clone())
            .with("commit", commit.as_str())
            .with("version", version.clone())
            .with("synced_at", now_iso())
            .with("skills", Value::from(inst.installed.clone()));
        lock.p_mut("packs")?.set(&id.key(), Value::Obj(entry))?;
        report.push(Value::Obj(
            Obj::new()
                .with("id", id.clone())
                .with("commit", commit.as_str())
                .with("version", version)
                .with("skills", Value::from(inst.installed))
                .with("skills_not_installed_in", Value::from(inst.blocked)),
        ));
    }
    if sub == "sync" {
        let keys: Vec<String> = lock.p("packs")?.entries().into_iter().map(|(k, _)| k).collect();
        for k in keys {
            if !refs.iter().any(|p| strict_eq(p.get("id"), &Value::from(k.as_str()))) {
                if let Some(o) = lock.p_mut("packs")?.as_obj_mut() {
                    o.remove(&k);
                }
            }
        }
        write_json(&lock_path, &lock)?;
    }
    let human = if report.is_empty() {
        "no packs configured in .nexum/project.yaml".to_string()
    } else {
        report
            .iter()
            .map(|r| {
                if sub == "status" {
                    format!(
                        "{} {}  ref={} locked={} actual={}",
                        if r.get("ok").truthy() { "ok     " } else { "STALE  " },
                        r.get("id").js_string(),
                        r.get("ref").js_string(),
                        r.get("locked").js_string(),
                        r.get("actual").js_string()
                    )
                } else {
                    let skills: Vec<String> = r.get("skills").as_arr().unwrap().iter().map(|s| s.js_string()).collect();
                    let blocked: Vec<String> =
                        r.get("skills_not_installed_in").as_arr().unwrap().iter().map(|s| s.js_string()).collect();
                    let v = r.get("version");
                    format!(
                        "synced {}@{}  {}{}{}",
                        r.get("id").js_string(),
                        if v.truthy() { v.js_string() } else { "?".into() },
                        r.get("commit").js_string(),
                        if skills.is_empty() { String::new() } else { format!("  skills: {}", skills.join(", ")) },
                        if blocked.is_empty() {
                            String::new()
                        } else {
                            format!("\n  ! skills not installed in {}: permission denied (e.g. the Codex sandbox protects .agents/). Run packs sync again with write access to that directory, then restart the agent.", blocked.join(", "))
                        }
                    )
                }
            })
            .collect::<Vec<_>>()
            .join("\n")
    };
    let failed = sub == "status" && report.iter().any(|r| !r.get("ok").truthy());
    io.emit(&human, Value::Obj(Obj::new().with("packs", Value::Arr(report))));
    Ok(if failed { 1 } else { 0 })
}

// ---------------------------------------------------------------------------
// resolve / new / profile

struct Resolved {
    profile: Value,
    raised: Option<(Value, Value)>,
    matched: Vec<Policy>,
    floor: Value,
    minimum_profile: Value,
    effective: Value,
    clamped: Vec<crate::config::Below>,
}

fn resolve_for(ctx: &Ctx, files: &[String], profile_id: &Value, overrides: &Value) -> Result<Resolved> {
    let matched = match_policies(ctx, files);
    let Floor { floor, minimum_profile } = floor_for(ctx, &matched)?;
    let mut profile = profile_id.or(ctx.default_profile.clone());
    let mut raised = None;
    if !ctx.profiles.contains(&profile.key()) {
        return usage(format!("unknown profile: {} (available: {})", profile.js_string(), profile_names(ctx)));
    }
    if !profile_level_ok(ctx, &profile, &minimum_profile)? {
        raised = Some((profile.clone(), minimum_profile.clone()));
        profile = minimum_profile.clone();
    }
    let eff = effective_knobs(ctx, &profile, overrides, &floor)?;
    Ok(Resolved { profile, raised, matched, floor, minimum_profile, effective: eff.effective, clamped: eff.clamped })
}

fn raised_value(r: &Resolved) -> Value {
    match &r.raised {
        Some((from, to)) => Value::Obj(Obj::new().with("from", from.clone()).with("to", to.clone())),
        None => Value::Null,
    }
}

fn cmd_resolve(root: &str, io: &mut Io) -> Result<i32> {
    let ctx = load_context(root)?;
    let files = list(io.flag("paths"));
    let overrides = Value::Obj(parse_overrides(io.flags)?);
    let r = resolve_for(&ctx, &files, io.flag("profile"), &overrides)?;
    let mut human = vec![
        format!(
            "profile: {}{}",
            r.profile.js_string(),
            match &r.raised {
                Some((from, to)) =>
                    format!("  (raised from {}: policy requires at least {})", from.js_string(), to.js_string()),
                None => String::new(),
            }
        ),
        format!("knobs:   {}", fmt_knobs(&r.effective)),
    ];
    if !r.clamped.is_empty() {
        human.push(format!(
            "clamped by policy: {}",
            r.clamped
                .iter()
                .map(|c| format!("{} {}->{}", c.knob, c.actual.js_string(), c.required.js_string()))
                .collect::<Vec<_>>()
                .join(", ")
        ));
    }
    human.push(if r.matched.is_empty() {
        "policies: none matched".into()
    } else {
        format!(
            "policies: {}",
            r.matched
                .iter()
                .map(|p| format!(
                    "{} [{}]{}{}",
                    p.id.js_string(),
                    p.source,
                    if p.minimum_profile.truthy() { format!(" min={}", p.minimum_profile.js_string()) } else { String::new() },
                    if p.reason.truthy() { format!(" — {}", p.reason.js_string()) } else { String::new() }
                ))
                .collect::<Vec<_>>()
                .join("; ")
        )
    });
    let mut profiles = Obj::new();
    for (k, v) in ctx.profiles.iter() {
        profiles.set(
            k.clone(),
            Value::Obj(Obj::new().with("level", v.level.clone()).with("knobs", v.knobs.clone()).with("description", v.description.clone())),
        );
    }
    let data = Obj::new()
        .with("profile", r.profile.clone())
        .with("raised", raised_value(&r))
        .with("knobs", r.effective.clone())
        .with("clamped", Value::Arr(r.clamped.iter().map(|c| c.to_value()).collect()))
        .with("minimum_profile", r.minimum_profile.clone())
        .with("policies", policy_summaries(&r.matched))
        .with("profiles", Value::Obj(profiles));
    io.emit(&human.join("\n"), Value::Obj(data));
    Ok(0)
}

/// The key in "## 目标 (Goal)" for template headings: first `(…)` group, lower-cased.
fn template_heading_key(h: &str) -> Result<String> {
    let t = js_trim_start(h.strip_prefix("##").unwrap_or(h));
    let mut rest = t;
    while let Some(open) = rest.find('(') {
        let after = &rest[open + 1..];
        match after.find(')') {
            Some(close) if close > 0 => return Ok(after[..close].to_lowercase()),
            _ => rest = after,
        }
    }
    Err(Error::Type("Cannot read properties of null (reading '1')".into()))
}

fn write_task_artifacts(task: &Task, knobs: &Value, title: &Value) -> Result<()> {
    let vars = [
        ("title", title.js_string()),
        ("id", task.contract.p("identity")?.p("id")?.js_string()),
        ("profile", task.contract.p("profile")?.p("id")?.js_string()),
    ];
    let depth = knobs.p("spec_depth")?;
    if !exists(&task.files.spec) {
        let name = if depth.is_str("full") { "spec-full.md" } else { "spec-brief.md" };
        write_text(&task.files.spec, &render(&template(name)?, &vars))?;
    } else {
        let required = required_sections(&depth.js_string())
            .ok_or_else(|| Error::Type("Cannot read properties of undefined (reading 'filter')".into()))?;
        let missing = missing_sections(&read_text(&task.files.spec)?, required);
        if !missing.is_empty() {
            let full_text = render(&template("spec-full.md")?, &vars);
            let full = parse_sections(&full_text);
            let mut add = Vec::new();
            for h in full_text.split('\n').filter(|l| l.starts_with("## ")) {
                let key = template_heading_key(h)?;
                if missing.contains(&key) {
                    add.push(format!("{h}\n{}\n", full.get(&key).cloned().unwrap_or_else(|| "undefined".into())));
                }
            }
            let current = read_text(&task.files.spec)?;
            write_text(&task.files.spec, &format!("{}\n\n{}", js_trim_end(&current), add.join("\n")))?;
        }
    }
    if knobs.get("plan").is_str("file") && !exists(&task.files.plan) {
        write_text(&task.files.plan, &render(&template("plan.md")?, &vars))?;
    }
    if knobs.get("review").is_str("independent") && !exists(&task.files.review) {
        write_text(&task.files.review, &render(&template("review.md")?, &vars))?;
    }
    Ok(())
}

fn random_slug() -> String {
    use std::time::{SystemTime, UNIX_EPOCH};
    let n = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0) ^ (std::process::id() as u128) << 20;
    let h = sha256(n.to_string().as_bytes());
    h["sha256:".len().."sha256:".len() + 6].to_string()
}

fn cmd_new(root: &str, io: &mut Io) -> Result<i32> {
    require_git(root)?;
    let ctx = load_context(root)?;
    let title = io.flag("title").clone();
    if !title.truthy() || matches!(title, Value::Bool(true)) {
        return usage("new requires --title");
    }
    let route = io.flag("route").or(Value::from("new"));
    if !(route.is_str("new") || route.is_str("update")) {
        return usage("--route must be new or update (direct work needs no task)");
    }
    let files = list(io.flag("paths"));
    let overrides = Value::Obj(parse_overrides(io.flags)?);
    let r = resolve_for(&ctx, &files, io.flag("profile"), &overrides)?;
    let date = local_date_stamp(&now_iso());
    let slug_src = match io.flag_value("slug") {
        Some(s) => slugify(&s.js_string()),
        None => slugify(&title.js_string()),
    };
    let slug = if slug_src.is_empty() { random_slug() } else { slug_src };
    let mut id = format!("{date}-{slug}");
    let mut n = 2;
    while exists(&task_dir(root, &id)) {
        id = format!("{date}-{slug}-{n}");
        n += 1;
    }
    let lock = load_packs_lock(root)?;
    let practices = io.flag_value("practices").unwrap_or(Value::from("builtin"));
    let tool = tool_id()?;
    let policies = policy_summaries(&r.matched);
    let packs: Vec<Value> = lock
        .p("packs")?
        .entries()
        .into_iter()
        .map(|(pid, l)| {
            Value::Obj(
                Obj::new()
                    .with("id", pid.as_str())
                    .with("ref", l.get("ref").clone())
                    .with("commit", l.get("commit").clone())
                    .with("version", l.get("version").clone()),
            )
        })
        .collect();
    let risk_high = r.minimum_profile.is_str("strict") || r.profile.is_str("strict");
    let identity = Obj::new()
        .with("id", id.as_str())
        .with("title", title.clone())
        .with("revision", 1i64)
        .with("created_at", now_iso())
        .with("created_by", Value::from(io.flag_value("by")))
        .with(
            "source",
            Value::Obj(
                Obj::new()
                    .with("type", io.flag_value("source-type").unwrap_or(Value::from("chat")))
                    .with("ref", Value::from(io.flag_value("source-ref"))),
            ),
        )
        .with("tool", tool.as_str());
    let profile_history = match &r.raised {
        Some((from, to)) => vec![Value::Obj(
            Obj::new().with("at", now_iso()).with("from", from.clone()).with("to", to.clone()).with("reason", "policy floor"),
        )],
        None => vec![],
    };
    let contract = Obj::new()
        .with("schema", CONTRACT_SCHEMA)
        .with("identity", Value::Obj(identity))
        .with("route", Value::Obj(Obj::new().with("decision", route.clone()).with("reason", Value::from(io.flag_value("reason")))))
        .with(
            "scope",
            Value::Obj(Obj::new().with("paths", Value::from(files.clone())).with(
                "risk",
                Value::Obj(
                    Obj::new()
                        .with("level", if risk_high { "high" } else { "unknown" })
                        .with("signals", Value::Arr(r.matched.iter().map(|p| p.reason.or(p.id.clone())).collect())),
                ),
            )),
        )
        .with(
            "profile",
            Value::Obj(
                Obj::new()
                    .with("id", r.profile.clone())
                    .with("requested", io.flag_value("profile").unwrap_or_else(|| ctx.default_profile.clone()))
                    .with("overrides", overrides.clone())
                    .with("knobs", r.effective.clone())
                    .with("floor", r.floor.clone())
                    .with("history", Value::Arr(profile_history)),
            ),
        )
        .with("policies", policies)
        .with(
            "capabilities",
            Value::Obj(
                Obj::new()
                    .with("plugin", tool.as_str())
                    .with("practices", practices)
                    .with("packs", Value::Arr(packs))
                    .with("standards", Value::Arr(vec![])),
            ),
        )
        .with(
            "approval",
            Value::Obj(Obj::new().with("required", r.effective.get("approval").is_str("before_code")).with("records", Value::Arr(vec![]))),
        );
    let base = head_commit(root)?;
    let contract = contract.with(
        "lifecycle",
        Value::Obj(Obj::new().with("status", "draft").with("base_commit", Value::from(base)).with(
            "history",
            Value::Arr(vec![Value::Obj(
                Obj::new().with("at", now_iso()).with("from", Value::Null).with("to", "draft").with("reason", "created").with("by", Value::Null),
            )]),
        )),
    );
    let dir = task_dir(root, &id);
    mkdir_p(&dir).map_err(|e| io_err(e, "mkdir", &dir))?;
    let task = Task {
        id: id.clone(),
        dir: dir.clone(),
        contract_path: join(&[&dir, "contract.json"]),
        contract: Value::Obj(contract),
        files: Files {
            spec: join(&[&dir, "spec.md"]),
            plan: join(&[&dir, "plan.md"]),
            review: join(&[&dir, "review.md"]),
            evidence: join(&[&dir, "evidence.json"]),
        },
        spec: None,
        plan: None,
        review: None,
        evidence: None,
    };
    write_task_artifacts(&task, &r.effective, &title)?;
    save_contract(&task)?;
    let mut created = vec!["contract.json".to_string(), "spec.md".to_string()];
    if exists(&task.files.plan) {
        created.push("plan.md".into());
    }
    if exists(&task.files.review) {
        created.push("review.md".into());
    }
    let mut human = vec![
        format!("created {}/ ({})", relative(root, &dir), created.join(", ")),
        format!(
            "profile: {}{}",
            r.profile.js_string(),
            match &r.raised {
                Some((from, _)) => format!("  (raised from {} by policy)", from.js_string()),
                None => String::new(),
            }
        ),
        format!("knobs:   {}", fmt_knobs(&r.effective)),
    ];
    if !r.matched.is_empty() {
        human.push(format!(
            "policies: {}",
            r.matched
                .iter()
                .map(|p| if p.reason.truthy() {
                    format!("{} — {}", p.id.js_string(), p.reason.js_string())
                } else {
                    p.id.js_string()
                })
                .collect::<Vec<_>>()
                .join("; ")
        ));
    }
    human.push(
        if task.contract.get("approval").get("required").truthy() {
            "approval: required before business code changes"
        } else {
            "approval: not required"
        }
        .into(),
    );
    let data = Obj::new()
        .with("id", id.as_str())
        .with("dir", relative(root, &dir))
        .with("created", Value::from(created))
        .with("contract", task.contract.clone());
    io.emit(&human.join("\n"), Value::Obj(data));
    Ok(0)
}

fn cmd_profile(root: &str, positional: &[String], io: &mut Io) -> Result<i32> {
    let id = positional.first().map(String::as_str);
    let to = match positional.get(1) {
        Some(t) if !t.is_empty() => t.clone(),
        _ => return usage("usage: profile <task> <profile> --reason R"),
    };
    let reason = match io.flag_value("reason") {
        Some(r) => r,
        None => return usage("changing a profile requires --reason"),
    };
    require_git(root)?;
    let ctx = load_context(root)?;
    let task = load_task(root, id)?;
    let id = task.id.clone();
    let mut c = task.contract.clone();
    let status = c.p("lifecycle")?.p("status")?.clone();
    if is_terminal(&status) {
        return guard(format!("{id} is {}", status.js_string()));
    }
    let to_profile = match ctx.profiles.get(&to) {
        Some(p) => p.clone(),
        None => return usage(format!("unknown profile: {to}")),
    };
    let cur_id = c.p("profile")?.p("id")?.clone();
    let from_level = ctx.profiles.get(&cur_id.key()).map(|p| p.level.clone()).unwrap_or(Value::Num(0.0));
    if crate::value::js_gt(&from_level, &to_profile.level) {
        return guard(format!(
            "downgrading {} -> {to} is not supported; create a new task if the scope really shrank",
            cur_id.js_string()
        ));
    }
    let mut files: Vec<String> = Vec::new();
    let scope_paths = c.p("scope")?.p("paths")?.iter_items("c.scope.paths")?;
    let changed = changed_files(root, c.p("lifecycle")?.p("base_commit")?)?;
    for f in scope_paths.iter().map(|v| v.js_string()).chain(changed) {
        if !files.contains(&f) {
            files.push(f);
        }
    }
    let mut overrides = c.p("profile")?.p("overrides")?.spread();
    for (k, v) in parse_overrides(io.flags)?.iter() {
        overrides.set(k.clone(), v.clone());
    }
    let overrides = Value::Obj(overrides);
    let r = resolve_for(&ctx, &files, &Value::from(to.as_str()), &overrides)?;
    let before = cur_id;
    {
        let prof = c.p_mut("profile")?;
        let mut np = prof.spread();
        np.set("id", r.profile.clone());
        np.set("overrides", overrides.clone());
        np.set("knobs", r.effective.clone());
        np.set("floor", r.floor.clone());
        let mut hist = prof.get("history").iter_items("c.profile.history")?;
        hist.push(Value::Obj(
            Obj::new().with("at", now_iso()).with("from", before.clone()).with("to", r.profile.clone()).with("reason", reason.clone()),
        ));
        np.set("history", Value::Arr(hist));
        *prof = Value::Obj(np);
    }
    c.set("policies", policy_summaries(&r.matched))?;
    let need_approval = r.effective.get("approval").is_str("before_code");
    let was_required = c.p("approval")?.p("required")?.truthy();
    c.p_mut("approval")?.set("required", need_approval)?;
    let title = c.p("identity")?.p("title")?.clone();
    let task_for_artifacts = Task { contract: c.clone(), ..task };
    write_task_artifacts(&task_for_artifacts, &r.effective, &title)?;
    let mut reloaded = load_task(root, Some(&id))?;
    reloaded.contract = c;
    let st = reloaded.contract.p("lifecycle")?.p("status")?.clone();
    if need_approval
        && !approval_state(&reloaded)?.valid
        && (st.is_str("approved") || st.is_str("implementing") || st.is_str("verifying"))
    {
        let why = format!("profile {} -> {}: approval required before continuing", before.js_string(), r.profile.js_string());
        transition(&mut reloaded, "draft", Value::from(why), &now_iso(), Value::Null)?;
    }
    save_contract(&reloaded)?;
    let status = reloaded.contract.p("lifecycle")?.p("status")?.clone();
    let mut human = vec![
        format!("{id}: {} -> {} ({})", before.js_string(), r.profile.js_string(), reason.js_string()),
        format!("knobs:  {}", fmt_knobs(&r.effective)),
    ];
    if need_approval && !was_required {
        human.push("approval: now required — complete the missing spec sections and plan, then ask for approval".into());
    }
    human.push(format!("status: {}", status.js_string()));
    let data = Obj::new()
        .with("id", id.as_str())
        .with("from", before)
        .with("to", r.profile.clone())
        .with("knobs", r.effective.clone())
        .with("status", status);
    io.emit(&human.join("\n"), Value::Obj(data));
    Ok(0)
}

// ---------------------------------------------------------------------------
// approve / status / tasks

fn spec_problems(task: &Task) -> Result<Vec<String>> {
    let mut problems = Vec::new();
    let knobs = task.contract.p("profile")?.p("knobs")?;
    let spec = match truthy_text(&task.spec) {
        Some(s) => s,
        None => return Ok(vec!["spec.md is missing".into()]),
    };
    let required = required_sections(&knobs.p("spec_depth")?.js_string())
        .ok_or_else(|| Error::Type("Cannot read properties of undefined (reading 'filter')".into()))?;
    let missing = missing_sections(spec, required);
    if !missing.is_empty() {
        problems.push(format!("spec.md is missing sections: {}", missing.join(", ")));
    }
    let acs = parse_acceptance_criteria(spec);
    if acs.is_empty() {
        problems.push("spec.md has no acceptance criteria (AC-xx)".into());
    }
    let empty: Vec<&str> = acs.iter().filter(|a| a.text.is_empty()).map(|a| a.id.as_str()).collect();
    if !empty.is_empty() {
        problems.push(format!("acceptance criteria without text: {}", empty.join(", ")));
    }
    let dups: Vec<&str> = acs.iter().filter(|a| a.duplicate).map(|a| a.id.as_str()).collect();
    if !dups.is_empty() {
        problems.push(format!("duplicate acceptance criteria ids: {}", dups.join(", ")));
    }
    if knobs.get("plan").is_str("file") && truthy_text(&task.plan).is_none() {
        problems.push("plan.md is required for this profile".into());
    }
    Ok(problems)
}

fn cmd_approve(root: &str, positional: &[String], io: &mut Io) -> Result<i32> {
    let id = positional.first().map(String::as_str);
    let by = match io.flag_value("by") {
        Some(b) => b,
        None => {
            return usage(
                "approve requires --by <human name>; only record an approval the human gave in this conversation",
            )
        }
    };
    let mut task = load_task(root, id)?;
    let id = task.id.clone();
    let c = &task.contract;
    if !c.p("approval")?.p("required")?.truthy() {
        return guard(format!("{id} ({}) does not require approval", c.p("profile")?.p("id")?.js_string()));
    }
    let st = c.p("lifecycle")?.p("status")?.clone();
    if !["draft", "approved", "implementing", "verifying", "blocked"].iter().any(|s| st.is_str(s)) {
        return guard(format!("{id} is {}", st.js_string()));
    }
    let problems = spec_problems(&task)?;
    if !problems.is_empty() {
        return Err(Error::Guard(format!("cannot approve {id}: the contract is incomplete"), problems));
    }
    let d = current_digests(&task)?;
    let record = Obj::new()
        .with("by", by.clone())
        .with("at", now_iso())
        .with("spec_digest", Value::from(d.spec_digest.clone()))
        .with("plan_digest", Value::from(d.plan_digest.clone()))
        .with("note", Value::from(io.flag_value("note")))
        .with("kind", "conversation");
    match task.contract.p_mut("approval")?.p_mut("records")? {
        Value::Arr(a) => a.push(Value::Obj(record)),
        _ => return Err(Error::Type("c.approval.records.push is not a function".into())),
    }
    if st.is_str("draft") {
        transition(&mut task, "approved", Value::from("approved"), &now_iso(), by.clone())?;
    }
    save_contract(&task)?;
    let status = task.contract.p("lifecycle")?.p("status")?.clone();
    let spec_d = d.spec_digest.clone().unwrap_or_default();
    let human = format!(
        "{id}: approved by {} (spec {}…{})\nstatus: {}",
        by.js_string(),
        slice_start(&spec_d, 19),
        match &d.plan_digest {
            Some(p) => format!(", plan {}…", slice_start(p, 19)),
            None => String::new(),
        },
        status.js_string()
    );
    let last = task.contract.get("approval").get("records").as_arr().and_then(|a| a.last()).cloned().unwrap_or(Value::Undefined);
    io.emit(&human, Value::Obj(Obj::new().with("id", id.as_str()).with("record", last).with("status", status)));
    Ok(0)
}

fn cmd_status(root: &str, positional: &[String], io: &mut Io) -> Result<i32> {
    let id = positional.first().map(String::as_str);
    let to = match positional.get(1) {
        Some(t) if !t.is_empty() => t.clone(),
        _ => return usage(format!("usage: status <task> <{}>", STATUSES.join("|"))),
    };
    let mut task = load_task(root, id)?;
    let id = task.id.clone();
    let at = now_iso();
    let reason = Value::from(io.flag_value("reason"));
    if to == "implementing" {
        let a = approval_state(&task)?;
        if a.required && !a.valid {
            return guard(format!("{id}: approval required before implementation — {}", a.reason.unwrap_or_else(|| "undefined".into())));
        }
        let has_acs = truthy_text(&task.spec).map(|s| !parse_acceptance_criteria(s).is_empty()).unwrap_or(false);
        if !has_acs {
            return guard(format!("{id}: write acceptance criteria in spec.md before implementing"));
        }
    }
    if to == "done" {
        require_git(root)?;
        let problems = done_problems(root, &task)?;
        if !problems.is_empty() {
            return Err(Error::Guard(format!("{id} cannot be done"), problems));
        }
    }
    if to == "approved" {
        return guard("use `approve <task> --by NAME` to record an approval");
    }
    transition(&mut task, &to, reason, &at, Value::from(io.flag_value("by")))?;
    save_contract(&task)?;
    let from = task.contract.get("lifecycle").get("history").as_arr().and_then(|h| h.last()).map(|e| e.get("from").clone());
    let from = match from {
        Some(f) => f.js_string(),
        None => return Err(Error::Type("Cannot read properties of undefined (reading 'from')".into())),
    };
    io.emit(&format!("{id}: {from} -> {to}"), Value::Obj(Obj::new().with("id", id.as_str()).with("status", to.as_str())));
    Ok(0)
}

fn latest_run(task: &Task) -> Value {
    match &task.evidence {
        Some(ev) if ev.truthy() => {
            let runs = ev.get("runs");
            if runs.truthy() {
                runs.as_arr().and_then(|r| r.first()).cloned().unwrap_or(Value::Undefined)
            } else {
                runs.clone()
            }
        }
        _ => Value::Undefined,
    }
}

fn done_problems(root: &str, task: &Task) -> Result<Vec<String>> {
    let mut problems = Vec::new();
    let ev = latest_run(task);
    if !ev.truthy() {
        return Ok(vec!["no evidence: run verify first".into()]);
    }
    if !ev.get("result").is_str("pass") {
        let reasons = ev.p("reasons")?.as_arr().cloned().unwrap_or_default();
        problems.push(format!(
            "latest verification result is {}: {}",
            ev.get("result").js_string(),
            reasons.iter().map(|r| r.js_string()).collect::<Vec<_>>().join("; ")
        ));
    }
    let cur = candidate(root)?;
    if !same_candidate(ev.get("candidate"), &cur) {
        problems.push("code changed after the latest verification (candidate fingerprint differs): run verify again".into());
    }
    let d = current_digests(task)?;
    if !strict_eq(ev.get("spec_digest"), &Value::from(d.spec_digest)) {
        problems.push("spec.md contract sections changed after the latest verification: run verify again".into());
    }
    let a = approval_state(task)?;
    if a.required && !a.valid {
        problems.push(format!("approval is not valid: {}", a.reason.unwrap_or_else(|| "undefined".into())));
    }
    Ok(problems)
}

fn cmd_tasks(root: &str, io: &mut Io) -> Result<i32> {
    let mut rows: Vec<Value> = Vec::new();
    for id in list_task_ids(root)? {
        let t = load_task(root, Some(&id))?;
        let st = t.contract.p("lifecycle")?.p("status")?.clone();
        if !io.flag("all").truthy() && is_terminal(&st) {
            continue;
        }
        let a = approval_state(&t)?;
        let ev = latest_run(&t);
        let approval = if a.required {
            if a.valid {
                "valid"
            } else if a.stale {
                "stale"
            } else {
                "missing"
            }
        } else {
            "n/a"
        };
        rows.push(Value::Obj(
            Obj::new()
                .with("id", id.as_str())
                .with("title", t.contract.p("identity")?.p("title")?.clone())
                .with("profile", t.contract.p("profile")?.p("id")?.clone())
                .with("status", st)
                .with("approval", approval)
                .with("evidence", if ev.truthy() { ev.get("result").clone() } else { Value::from("none") }),
        ));
    }
    let human = if rows.is_empty() {
        if io.flag("all").truthy() { "no tasks" } else { "no active tasks" }.to_string()
    } else {
        rows.iter()
            .map(|r| {
                format!(
                    "{} {} {}  approval={} evidence={}  — {}",
                    pad_end(&r.get("status").js_string(), 12),
                    pad_end(&r.get("profile").js_string(), 7),
                    r.get("id").js_string(),
                    r.get("approval").js_string(),
                    r.get("evidence").js_string(),
                    r.get("title").js_string()
                )
            })
            .collect::<Vec<_>>()
            .join("\n")
    };
    io.emit(&human, Value::Obj(Obj::new().with("tasks", Value::Arr(rows))));
    Ok(0)
}

// ---------------------------------------------------------------------------
// standards

fn score_standard(s: &Standard, words: &[String], files: &[String]) -> i64 {
    let mut score = 0;
    let hay = format!("{} {}", s.id, s.description.js_string()).to_lowercase();
    for w in words {
        if !w.is_empty() && hay.contains(&w.to_lowercase()) {
            score += 2;
        }
    }
    if standard_matches(s, files) {
        score += 3;
    }
    score
}

fn cmd_standards(root: &str, positional: &[String], io: &mut Io) -> Result<i32> {
    let sub = positional.first().filter(|s| !s.is_empty()).cloned().unwrap_or_else(|| "list".into());
    let ctx = load_context(root)?;
    let all = load_standards(&ctx)?;
    if sub == "list" {
        let words: Vec<String> = list(io.flag("query"))
            .iter()
            .flat_map(|w| w.split(is_ws).map(String::from).collect::<Vec<_>>())
            .collect();
        let words: Vec<String> = {
            // `w.split(/\s+/)` keeps empty strings only at the ends; they never score.
            words.into_iter().collect()
        };
        let files = list(io.flag("paths"));
        let mut rows: Vec<(Standard, i64)> = all.iter().map(|s| (s.clone(), score_standard(s, &words, &files))).collect();
        rows.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| locale_compare(&a.0.id, &b.0.id)));
        let human = if rows.is_empty() {
            "no standards indexed (packs: standards/index.yml, project: .nexum/standards/index.yml)".to_string()
        } else {
            rows.iter()
                .map(|(s, score)| {
                    format!(
                        "{}  {}{}  — {}",
                        pad_start(&score.to_string(), 2),
                        s.id,
                        if s.exists { "" } else { "  (MISSING FILE)" },
                        s.description.js_string()
                    )
                })
                .collect::<Vec<_>>()
                .join("\n")
        };
        let data: Vec<Value> = rows
            .iter()
            .map(|(s, score)| {
                Value::Obj(
                    Obj::new()
                        .with("id", s.id.as_str())
                        .with("description", s.description.clone())
                        .with("applies_to", Value::Arr(s.applies_to.clone()))
                        .with("score", *score)
                        .with("exists", s.exists)
                        .with("path", relative(root, &s.path)),
                )
            })
            .collect();
        io.emit(&human, Value::Obj(Obj::new().with("standards", Value::Arr(data))));
        return Ok(0);
    }
    if sub == "inject" {
        let id = positional.get(1).map(String::as_str);
        let ids: Vec<String> = positional.iter().skip(2).cloned().collect();
        if ids.is_empty() {
            return usage("usage: standards inject <task> <standard-id...>");
        }
        let mut task = load_task(root, id)?;
        let mut chosen = Vec::new();
        for sid in &ids {
            let s = match all.iter().find(|x| &x.id == sid) {
                Some(s) => s,
                None => return usage(format!("unknown standard: {sid} (see standards list)")),
            };
            if !s.exists {
                return usage(format!("standard file missing: {}", relative(root, &s.path)));
            }
            chosen.push(s.clone());
        }
        let caps = task.contract.p_mut("capabilities")?;
        let current = caps.p("standards")?.clone();
        let mut list0: Vec<Value> = match &current {
            Value::Arr(a) => a.iter().filter(|x| !ids.iter().any(|i| x.get("id").is_str(i))).cloned().collect(),
            _ => return Err(Error::Type("task.contract.capabilities.standards.filter is not a function".into())),
        };
        for s in &chosen {
            list0.push(Value::Obj(
                Obj::new().with("id", s.id.as_str()).with("digest", Value::from(s.digest.clone())).with("injected_at", now_iso()),
            ));
        }
        caps.set("standards", Value::Arr(list0))?;
        save_contract(&task)?;
        let mut human_parts = Vec::new();
        let mut contents = Obj::new();
        for s in &chosen {
            let text = read_text(&s.path)?;
            human_parts.push(format!("===== {} ({}) =====\n{}\n", s.id, relative(root, &s.path), js_trim(&text)));
            contents.set(s.id.clone(), Value::from(text));
        }
        let data = Obj::new()
            .with("recorded", Value::Arr(chosen.iter().map(|s| Value::from(s.id.as_str())).collect()))
            .with("contents", Value::Obj(contents));
        io.emit(&human_parts.join("\n"), Value::Obj(data));
        return Ok(0);
    }
    if sub == "index" {
        let missing_files: Vec<Value> = all
            .iter()
            .filter(|s| !s.exists)
            .map(|s| Value::Obj(Obj::new().with("id", s.id.as_str()).with("path", relative(root, &s.path))))
            .collect();
        let unindexed: Vec<Value> = unindexed_standards(&ctx)?
            .iter()
            .map(|u| Value::Obj(Obj::new().with("source", u.source.clone()).with("path", relative(root, &u.path))))
            .collect();
        let mut human = vec![if unindexed.is_empty() {
            "every standard file is indexed".to_string()
        } else {
            format!(
                "not in index.yml (add a one-line description):\n{}",
                unindexed.iter().map(|u| format!("  {}", u.get("path").js_string())).collect::<Vec<_>>().join("\n")
            )
        }];
        if !missing_files.is_empty() {
            human.push(format!(
                "indexed but missing:\n{}",
                missing_files
                    .iter()
                    .map(|m| format!("  {} -> {}", m.get("id").js_string(), m.get("path").js_string()))
                    .collect::<Vec<_>>()
                    .join("\n")
            ));
        }
        let failed = !missing_files.is_empty();
        io.emit(
            &human.join("\n"),
            Value::Obj(Obj::new().with("unindexed", Value::Arr(unindexed)).with("missing_files", Value::Arr(missing_files))),
        );
        return Ok(if failed { 1 } else { 0 });
    }
    usage("usage: standards list|inject|index")
}

// ---------------------------------------------------------------------------
// verify

#[cfg(unix)]
fn signal_name(n: i32) -> String {
    let name = match n {
        1 => "SIGHUP",
        2 => "SIGINT",
        3 => "SIGQUIT",
        4 => "SIGILL",
        5 => "SIGTRAP",
        6 => "SIGABRT",
        8 => "SIGFPE",
        9 => "SIGKILL",
        11 => "SIGSEGV",
        13 => "SIGPIPE",
        14 => "SIGALRM",
        15 => "SIGTERM",
        _ => {
            if n == libc::SIGBUS {
                "SIGBUS"
            } else if n == libc::SIGUSR1 {
                "SIGUSR1"
            } else if n == libc::SIGUSR2 {
                "SIGUSR2"
            } else if n == libc::SIGSYS {
                "SIGSYS"
            } else if n == libc::SIGXCPU {
                "SIGXCPU"
            } else if n == libc::SIGXFSZ {
                "SIGXFSZ"
            } else {
                return format!("SIG{n}");
            }
        }
    };
    name.to_string()
}

struct RunOutput {
    status: Option<i32>,
    signal: Option<String>,
    stdout: Vec<u8>,
    stderr: Vec<u8>,
}

fn spawn_with_timeout(shell: &str, run: &str, root: &str, timeout: Duration) -> Option<RunOutput> {
    let mut cmd = Command::new(shell);
    cmd.arg("-c").arg(run).current_dir(root).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    let ci = std::env::var("CI").ok().filter(|v| !v.is_empty()).unwrap_or_else(|| "1".into());
    cmd.env("CI", ci).env("FORCE_COLOR", "0");
    let mut child = cmd.spawn().ok()?;
    let mut out_pipe = child.stdout.take().unwrap();
    let mut err_pipe = child.stderr.take().unwrap();
    let t_out = std::thread::spawn(move || {
        let mut b = Vec::new();
        let _ = out_pipe.read_to_end(&mut b);
        b
    });
    let t_err = std::thread::spawn(move || {
        let mut b = Vec::new();
        let _ = err_pipe.read_to_end(&mut b);
        b
    });
    let started = Instant::now();
    let mut timed_out = false;
    let status = loop {
        match child.try_wait() {
            Ok(Some(s)) => break Some(s),
            Ok(None) => {}
            Err(_) => break None,
        }
        if !timed_out && started.elapsed() >= timeout {
            timed_out = true;
            #[cfg(unix)]
            unsafe {
                libc::kill(child.id() as i32, libc::SIGTERM);
            }
            #[cfg(not(unix))]
            {
                let _ = child.kill();
            }
        }
        std::thread::sleep(Duration::from_millis(5));
    };
    let stdout = t_out.join().unwrap_or_default();
    let stderr = t_err.join().unwrap_or_default();
    let (code, signal) = match status {
        Some(s) => {
            #[cfg(unix)]
            {
                use std::os::unix::process::ExitStatusExt;
                (s.code(), s.signal().map(signal_name))
            }
            #[cfg(not(unix))]
            {
                if timed_out {
                    (None, Some("SIGTERM".to_string()))
                } else {
                    (s.code(), None)
                }
            }
        }
        None => (None, None),
    };
    Some(RunOutput { status: code, signal, stdout, stderr })
}

fn run_command(root: &str, cmd: &Value) -> Value {
    let started = Instant::now();
    let shell = match std::env::var("SHELL") {
        Ok(s) if !s.is_empty() && !s.ends_with("fish") => s,
        _ => "sh".into(),
    };
    let timeout_s = cmd.get("timeout_s").or(Value::Num(1800.0)).to_number();
    let timeout =
        if timeout_s.is_finite() && timeout_s > 0.0 { Duration::from_secs_f64(timeout_s) } else { Duration::from_secs(u64::MAX / 4) };
    let r = spawn_with_timeout(&shell, &cmd.get("run").js_string(), root, timeout);
    let (status, signal, output) = match r {
        Some(o) => (
            o.status,
            o.signal,
            format!("{}{}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr)),
        ),
        None => (None, None, String::new()),
    };
    let lines: Vec<&str> = output.split('\n').collect();
    let tail_lines = lines[lines.len().saturating_sub(40)..].join("\n");
    let units: Vec<u16> = tail_lines.encode_utf16().collect();
    let tail = utf16_value(units[units.len().saturating_sub(6000)..].to_vec());
    Value::Obj(
        Obj::new()
            .with("id", cmd.get("id").clone())
            .with("run", cmd.get("run").clone())
            .with("source", cmd.get("source").clone())
            .with("required", !matches!(cmd.get("required"), Value::Bool(false)))
            .with("exit_code", match status {
                Some(c) => Value::from(c as i64),
                None => Value::Null,
            })
            .with("signal", Value::from(signal))
            .with("duration_ms", started.elapsed().as_millis() as i64)
            .with("output_tail", tail),
    )
}

fn test_referenced(root: &str, name: &str) -> Vec<String> {
    let ex = format!(":(exclude){NEXUM_DIR}");
    let r = Command::new("git")
        .args(["grep", "-l", "-F", "--untracked", "-e", name, "--", ".", &ex])
        .current_dir(root)
        .stdin(Stdio::null())
        .output();
    match r {
        Ok(o) if o.status.code() == Some(0) => {
            String::from_utf8_lossy(&o.stdout).split('\n').filter(|s| !s.is_empty()).map(String::from).collect()
        }
        _ => Vec::new(),
    }
}

/// `verdict` from `/^Verdict:\s*(\w+)/m`, lower-cased.
fn review_verdict(review: &str) -> Option<String> {
    for start in line_starts(review) {
        let rest = &review[start..];
        if let Some(after) = rest.strip_prefix("Verdict:") {
            let after = js_trim_start(after);
            let word: String = after.chars().take_while(|c| c.is_ascii_alphanumeric() || *c == '_').collect();
            if !word.is_empty() {
                return Some(word.to_lowercase());
            }
        }
    }
    None
}

fn in_scope(f: &str, p: &str) -> bool {
    if p.contains('*') || p.contains('?') {
        return glob_match(p, f);
    }
    let base = p.trim_end_matches('/');
    f == base || f.starts_with(&format!("{base}/"))
}

fn cmd_verify(root: &str, positional: &[String], io: &mut Io) -> Result<i32> {
    require_git(root)?;
    let id = positional.first().map(String::as_str);
    let ctx = load_context(root)?;
    let mut task = load_task(root, id)?;
    let id = task.id.clone();
    let status = task.contract.p("lifecycle")?.p("status")?.clone();
    if is_terminal(&status) {
        return guard(format!("{id} is {}", status.js_string()));
    }
    let mut evidence = match &task.evidence {
        Some(e) if e.truthy() => e.clone(),
        _ => Value::Obj(
            Obj::new()
                .with("schema", EVIDENCE_SCHEMA)
                .with("task", id.as_str())
                .with("manual", Value::Obj(Obj::new()))
                .with("runs", Value::Arr(vec![])),
        ),
    };

    let manual_flag = io.flag("manual").clone();
    if manual_flag.truthy() {
        let ac_id = manual_flag.js_string();
        let (note, by) = match (io.flag_value("note"), io.flag_value("by")) {
            (Some(n), Some(b)) => (n, b),
            _ => return usage("--manual needs --note \"what was checked and the outcome\" and --by NAME"),
        };
        let acs = truthy_text(&task.spec).map(parse_acceptance_criteria).unwrap_or_default();
        if !acs.iter().any(|a| manual_flag.is_str(&a.id)) {
            return usage(format!("{ac_id} is not an acceptance criterion in spec.md"));
        }
        let record = Obj::new().with("by", by).with("at", now_iso()).with("note", note).with("candidate", candidate(root)?);
        evidence.p_mut("manual")?.set(&ac_id, Value::Obj(record))?;
        write_json(&task.files.evidence, &evidence)?;
        let m = evidence.get("manual").get(&ac_id).clone();
        io.emit(
            &format!("{id}: manual check recorded for {ac_id} (bound to the current candidate; re-record if code changes)"),
            Value::Obj(Obj::new().with("id", id.as_str()).with("manual", m)),
        );
        return Ok(0);
    }

    let mut reasons: Vec<String> = Vec::new();
    let mut warnings: Vec<String> = Vec::new();
    let knobs = task.contract.p("profile")?.p("knobs")?.clone();
    reasons.extend(spec_problems(&task)?);
    let spec = truthy_text(&task.spec);
    let acs = spec.map(parse_acceptance_criteria).unwrap_or_default();
    let vmap = spec.map(parse_verification_map).unwrap_or_default();

    // commands: required ones + those referenced by the spec (+ --only filter)
    let mut referenced: Vec<String> = Vec::new();
    for (_, via) in vmap.iter() {
        for v in via {
            if v.kind == "cmd" && !referenced.contains(&v.r#ref) {
                referenced.push(v.r#ref.clone());
            }
        }
    }
    for u in referenced.iter().filter(|r| !ctx.commands.iter().any(|c| c.get("id").is_str(r))) {
        reasons.push(format!("spec references unknown command cmd:{u} (define it in .nexum/project.yaml or a pack)"));
    }
    let only = list(io.flag("only"));
    let mut to_run: Vec<&Value> = ctx
        .commands
        .iter()
        .filter(|c| !matches!(c.get("required"), Value::Bool(false)) || referenced.iter().any(|r| c.get("id").is_str(r)))
        .collect();
    if !only.is_empty() {
        to_run.retain(|c| only.iter().any(|o| c.get("id").is_str(o)));
    }
    if to_run.is_empty() {
        warnings.push("no verification commands configured or selected".into());
    }

    let before = candidate(root)?;
    let results: Vec<Value> = to_run.iter().map(|c| run_command(root, c)).collect();
    let after = candidate(root)?;
    if !same_candidate(&before, &after) {
        reasons.push("the working tree changed while verification was running (commands must not modify sources); fix and re-run".into());
    }
    let exit_ok = |r: &Value| matches!(r.get("exit_code"), Value::Num(n) if *n == 0.0);
    for r in &results {
        if r.get("required").truthy() && !exit_ok(r) {
            let ec = r.get("exit_code");
            let shown = if ec.is_nullish() { r.get("signal").js_string() } else { ec.js_string() };
            reasons.push(format!("command {} failed (exit {shown})", r.get("id").js_string()));
        }
    }
    let passed: Vec<&Value> = results.iter().filter(|r| exit_ok(r)).map(|r| r.get("id")).collect();
    let all_required_passed = results.iter().filter(|r| r.get("required").truthy()).all(exit_ok);

    // review
    let review_required = knobs.get("review").is_str("independent");
    let verdict: Option<String> = truthy_text(&task.review).and_then(review_verdict);
    if review_required && verdict.as_deref() != Some("pass") {
        reasons.push(format!(
            "independent review required: review.md verdict is {}",
            verdict.clone().unwrap_or_else(|| "missing".into())
        ));
    }

    // acceptance criteria tracing
    let tests_knob = knobs.get("tests").js_string();
    let manual_records = evidence.get("manual").clone();
    let mut ac_results: Vec<(String, String, Vec<Value>)> = Vec::new();
    for ac in acs.iter().filter(|a| !a.duplicate) {
        let via = vmap.get(&ac.id).cloned().unwrap_or_default();
        if via.is_empty() {
            ac_results.push((ac.id.clone(), "uncovered".into(), Vec::new()));
            continue;
        }
        let mut checks: Vec<(String, bool, Value)> = Vec::new();
        for v in &via {
            let (ok, detail) = match v.kind.as_str() {
                "cmd" => {
                    let ok = passed.iter().any(|p| p.is_str(&v.r#ref));
                    let detail = if ok {
                        "passed"
                    } else if results.iter().any(|r| r.get("id").is_str(&v.r#ref)) {
                        "failed"
                    } else {
                        "not run"
                    };
                    (ok, detail.to_string())
                }
                "test" => {
                    let wh = test_referenced(root, &v.r#ref);
                    let ok = !wh.is_empty() && all_required_passed && !results.is_empty();
                    let detail = if wh.is_empty() {
                        "test name not found in repository".to_string()
                    } else {
                        format!("found in {}", wh.iter().take(3).cloned().collect::<Vec<_>>().join(", "))
                    };
                    (ok, detail)
                }
                "review" => {
                    // review=self has no review.md: the agent's own review covers the AC unless a
                    // review.md exists and says otherwise.
                    if !review_required && verdict.is_none() {
                        (true, "self-review (review=self)".to_string())
                    } else {
                        (
                            verdict.as_deref() == Some("pass"),
                            format!("review verdict {}", verdict.clone().unwrap_or_else(|| "missing".into())),
                        )
                    }
                }
                _ => {
                    let m = manual_records.p(&ac.id)?.clone();
                    let fresh = m.truthy() && same_candidate(m.get("candidate"), &after);
                    let detail = if m.truthy() {
                        if fresh {
                            format!("checked by {}: {}", m.get("by").js_string(), m.get("note").js_string())
                        } else {
                            "manual record is from an older candidate".to_string()
                        }
                    } else {
                        "no manual record (verify --manual)".to_string()
                    };
                    (fresh, detail)
                }
            };
            let obj = Obj::new().with("kind", v.kind.as_str()).with("ref", v.r#ref.as_str()).with("ok", ok).with("detail", detail);
            checks.push((v.kind.clone(), ok, Value::Obj(obj)));
        }
        let ok = checks.iter().all(|c| c.1);
        let manual_only = checks.iter().all(|c| c.0 == "manual");
        if ok && manual_only && tests_knob != "affected" {
            warnings.push(format!("{} is verified only manually under tests={tests_knob}", ac.id));
        }
        if ok && checks.iter().all(|c| c.0 == "review") && !review_required {
            warnings.push(format!("{} is covered only by the agent's self-review", ac.id));
        }
        let status = if ok {
            if manual_only {
                "manual"
            } else {
                "pass"
            }
        } else {
            "fail"
        };
        ac_results.push((ac.id.clone(), status.into(), checks.into_iter().map(|c| c.2).collect()));
    }
    for (acid, status, via) in &ac_results {
        if status == "uncovered" {
            if tests_knob == "affected" {
                warnings.push(format!("{acid} has no verification mapping"));
            } else {
                reasons.push(format!("{acid} has no verification mapping (tests={tests_knob} requires every AC to be traced)"));
            }
        } else if status == "fail" {
            let bad: Vec<String> = via
                .iter()
                .filter(|v| !v.get("ok").truthy())
                .map(|v| format!("{}:{} {}", v.get("kind").js_string(), v.get("ref").js_string(), v.get("detail").js_string()))
                .collect();
            reasons.push(format!("{acid} not verified: {}", bad.join("; ")));
        }
    }

    // policy re-check on the real diff
    let lifecycle = task.contract.p("lifecycle")?.clone();
    let files = changed_files(root, lifecycle.p("base_commit")?)?;
    let scope_paths: Vec<String> =
        task.contract.p("scope")?.p("paths")?.iter_items("c.scope.paths")?.iter().map(|v| v.js_string()).collect();
    let mut union: Vec<String> = Vec::new();
    for f in files.iter().chain(scope_paths.iter()) {
        if !union.contains(f) {
            union.push(f.clone());
        }
    }
    let matched = match_policies(&ctx, &union);
    let Floor { floor, minimum_profile } = floor_for(&ctx, &matched)?;
    let below = compare_knobs(&ctx.knobs, &knobs, &floor)?;
    let profile_id = task.contract.p("profile")?.p("id")?.clone();
    let level_ok = !ctx.profiles.contains(&profile_id.key()) || profile_level_ok(&ctx, &profile_id, &minimum_profile)?;
    if !level_ok {
        reasons.push(format!(
            "changes touch paths that require at least {} (policies: {}); raise the task profile",
            minimum_profile.js_string(),
            matched.iter().filter(|p| p.minimum_profile.truthy()).map(|p| p.id.js_string()).collect::<Vec<_>>().join(", ")
        ));
    } else if !below.is_empty() {
        reasons.push(format!(
            "knobs below policy floor: {}",
            below
                .iter()
                .map(|b| format!("{}={} < {}", b.knob, b.actual.js_string(), b.required.js_string()))
                .collect::<Vec<_>>()
                .join(", ")
        ));
    }
    let undeclared: Vec<&String> =
        files.iter().filter(|f| !scope_paths.is_empty() && !scope_paths.iter().any(|p| in_scope(f, p))).collect();
    if !undeclared.is_empty() && !scope_paths.is_empty() {
        warnings.push(format!(
            "changed files outside declared scope: {}{}",
            undeclared.iter().take(10).map(|s| s.as_str()).collect::<Vec<_>>().join(", "),
            if undeclared.len() > 10 { " …" } else { "" }
        ));
    }

    // approval
    let a = approval_state(&task)?;
    if a.required && !a.valid {
        reasons.push(format!("approval is not valid: {}", a.reason.clone().unwrap_or_else(|| "undefined".into())));
    }
    if a.required && a.plan_changed {
        warnings.push("plan.md steps changed after approval (recorded; no re-approval needed)".into());
    }

    // standards drift
    let current = load_standards(&ctx)?;
    let injected = task.contract.p("capabilities")?.p("standards")?.or(Value::Arr(vec![]));
    for s in injected.iter_items("c.capabilities.standards")? {
        let sid = s.get("id");
        match current.iter().find(|x| sid.is_str(&x.id)) {
            None => warnings.push(format!("injected standard {} no longer exists", sid.js_string())),
            Some(now) => {
                if !strict_eq(&Value::from(now.digest.clone()), s.get("digest")) {
                    warnings.push(format!("injected standard {} changed since injection; re-read it", sid.js_string()));
                }
            }
        }
    }

    let result = if reasons.is_empty() { "pass" } else { "fail" };
    let spec_digest = current_digests(&task)?.spec_digest;
    let acceptance: Vec<Value> = ac_results
        .iter()
        .map(|(i, s, via)| Value::Obj(Obj::new().with("id", i.as_str()).with("status", s.as_str()).with("via", Value::Arr(via.clone()))))
        .collect();
    let run = Obj::new()
        .with("at", now_iso())
        .with("tool", tool_id()?)
        .with("result", result)
        .with("reasons", Value::from(reasons.clone()))
        .with("warnings", Value::from(warnings.clone()))
        .with("candidate", after.clone())
        .with("spec_digest", Value::from(spec_digest))
        .with("profile", profile_id.clone())
        .with("knobs", knobs.clone())
        .with("commands", Value::Arr(results.clone()))
        .with("acceptance", Value::Arr(acceptance))
        .with(
            "policy",
            Value::Obj(
                Obj::new()
                    .with("changed_files", Value::from(files.clone()))
                    .with("matched", Value::Arr(matched.iter().map(|p| p.id.clone()).collect()))
                    .with("floor", floor.clone())
                    .with("minimum_profile", minimum_profile.clone()),
            ),
        )
        .with("review", Value::Obj(Obj::new().with("required", review_required).with("verdict", Value::from(verdict.clone()))))
        .with("approval", Value::Obj(Obj::new().with("required", a.required).with("valid", a.valid)));
    let run = Value::Obj(run);
    let mut runs = vec![run.clone()];
    let old = evidence.get("runs").or(Value::Arr(vec![]));
    runs.extend(old.iter_items("evidence.runs")?);
    runs.truncate(20);
    evidence.set("runs", Value::Arr(runs))?;
    evidence.set("schema", EVIDENCE_SCHEMA)?;
    evidence.set("task", id.as_str())?;
    write_json(&task.files.evidence, &evidence)?;
    if status.is_str("implementing") {
        transition(&mut task, "verifying", Value::from("verify run"), &now_iso(), Value::Null)?;
        save_contract(&task)?;
    }

    let head = after.get("head");
    let mut human = vec![format!(
        "{id}: {}  (candidate {}{})",
        result.to_uppercase(),
        if head.truthy() { slice_start(&head.js_string(), 10) } else { "no-commit".into() },
        if after.get("dirty").truthy() { "+dirty" } else { "" }
    )];
    for r in &results {
        human.push(format!(
            "  {} cmd:{}  ({}, {}ms)",
            if exit_ok(r) { "ok  " } else { "FAIL" },
            r.get("id").js_string(),
            r.get("run").js_string(),
            r.get("duration_ms").js_string()
        ));
    }
    for (i, s, _) in &ac_results {
        human.push(format!("  {} {i}", pad_end(s, 9)));
    }
    if review_required {
        human.push(format!("  review    {}", verdict.clone().unwrap_or_else(|| "missing".into())));
        human.push(format!("  candidate {}", format_candidate(&after)));
    }
    for r in &reasons {
        human.push(format!("  ✗ {r}"));
    }
    for w in &warnings {
        human.push(format!("  ! {w}"));
    }
    if result == "pass" {
        human.push("  next: status <task> done".into());
    }
    let data = Obj::new()
        .with("id", id.as_str())
        .with("result", result)
        .with("reasons", Value::from(reasons))
        .with("warnings", Value::from(warnings))
        .with("run", run);
    io.emit(&human.join("\n"), Value::Obj(data));
    Ok(if result != "pass" { 1 } else { 0 })
}

// ---------------------------------------------------------------------------
// check

fn check_task_config(ctx: &Ctx, root: &str, c: &Value, st: &Value, is_git: bool, pfx: &str, errors: &mut Vec<String>, warnings: &mut Vec<String>) -> Result<()> {
    let knobs_v = c.p("profile")?.p("knobs")?.or(Value::Obj(Obj::new()));
    for (k, v) in knobs_v.entries() {
        let ok = match ctx.knobs.get(&k).filter(|x| x.truthy()) {
            Some(Value::Arr(vals)) => vals.iter().any(|x| strict_eq(x, &v)),
            Some(Value::Str(s)) => v.as_str().is_some_and(|x| s.contains(x)),
            _ => false,
        };
        if !ok {
            errors.push(format!("{pfx} invalid knob {k}={}", v.js_string()));
        }
    }
    if !is_terminal(st) {
        let files = if is_git { changed_files(root, c.p("lifecycle")?.p("base_commit")?)? } else { Vec::new() };
        let mut union = files.clone();
        for p in c.p("scope")?.p("paths")?.iter_items("c.scope.paths")? {
            let s = p.js_string();
            if !union.contains(&s) {
                union.push(s);
            }
        }
        let matched = match_policies(ctx, &union);
        let Floor { floor, minimum_profile } = floor_for(ctx, &matched)?;
        let pid = c.p("profile")?.p("id")?.clone();
        if ctx.profiles.contains(&pid.key()) && !profile_level_ok(ctx, &pid, &minimum_profile)? {
            errors.push(format!(
                "{pfx} profile {} is below policy minimum {}",
                pid.js_string(),
                minimum_profile.js_string()
            ));
        }
        let below = compare_knobs(&ctx.knobs, c.p("profile")?.p("knobs")?, &floor)?;
        if !below.is_empty() {
            errors.push(format!(
                "{pfx} knobs below policy floor: {}",
                below
                    .iter()
                    .map(|b| format!("{}={}<{}", b.knob, b.actual.js_string(), b.required.js_string()))
                    .collect::<Vec<_>>()
                    .join(", ")
            ));
        }
        let approval_knob = c.p("profile")?.p("knobs")?.p("approval")?.clone();
        let required = c.p("approval")?.p("required")?.clone();
        if !strict_eq(&required, &Value::Bool(approval_knob.is_str("before_code"))) {
            errors.push(format!("{pfx} approval.required disagrees with knob approval={}", approval_knob.js_string()));
        }
    }
    let current = load_standards(ctx)?;
    for s in c.p("capabilities")?.p("standards")?.or(Value::Arr(vec![])).iter_items("c.capabilities.standards")? {
        let sid = s.p("id")?;
        match current.iter().find(|x| sid.is_str(&x.id)) {
            None => warnings.push(format!("{pfx} injected standard {} no longer exists", sid.js_string())),
            Some(now) => {
                if !strict_eq(&Value::from(now.digest.clone()), s.get("digest")) {
                    warnings.push(format!("{pfx} injected standard {} changed since injection", sid.js_string()));
                }
            }
        }
    }
    Ok(())
}

fn cmd_check(root: &str, positional: &[String], io: &mut Io) -> Result<i32> {
    let mut errors: Vec<String> = Vec::new();
    let mut warnings: Vec<String> = Vec::new();
    let ctx = match load_context(root) {
        Ok(c) => Some(c),
        Err(e) => {
            errors.push(format!("config: {}", e.message()));
            None
        }
    };
    if let Some(ctx) = ctx.as_ref().filter(|c| c.project.is_some()) {
        let lock = load_packs_lock(root)?;
        for e in &ctx.packs {
            let rid = e.r#ref.get("id");
            let l = lock.p("packs")?.get(&rid.key()).clone();
            if e.pack.missing {
                errors.push(format!("pack {}: not checked out (run packs sync)", rid.js_string()));
                continue;
            }
            if !l.truthy() {
                errors.push(format!("pack {}: not in packs.lock.json (run packs sync)", rid.js_string()));
                continue;
            }
            let actual = if exists(&join(&[&e.pack.dir, ".git"])) {
                js_trim(&git_out(&e.pack.dir, &["rev-parse", "HEAD"])?).to_string()
            } else {
                format!("local:{}", tree_digest(&e.pack.dir)?)
            };
            let lc = l.p("commit")?.js_string();
            if !l.get("commit").is_str(&actual) {
                errors.push(format!(
                    "pack {}: checkout {} differs from lock {} (run packs sync)",
                    rid.js_string(),
                    slice_start(&actual, 12),
                    slice_start(&lc, 12)
                ));
            }
            let lref = l.get("ref").or(Value::Null);
            let rref = e.r#ref.get("ref").or(Value::Null);
            if !strict_eq(&lref, &rref) {
                warnings.push(format!(
                    "pack {}: ref changed {} -> {} (run packs sync --update)",
                    rid.js_string(),
                    l.get("ref").js_string(),
                    e.r#ref.get("ref").js_string()
                ));
            }
        }
    }
    let ids: Vec<String> = match positional.first().filter(|s| !s.is_empty()) {
        Some(id) => vec![id.clone()],
        None => list_task_ids(root)?,
    };
    let is_git = find_repo_root(root)?.is_some();
    for id in &ids {
        let task = match load_task(root, Some(id)) {
            Ok(t) => t,
            Err(e) => {
                errors.push(e.message().to_string());
                continue;
            }
        };
        let c = &task.contract;
        let pfx = format!("{id}:");
        if !c.get("schema").is_str(CONTRACT_SCHEMA) {
            errors.push(format!("{pfx} contract schema must be {CONTRACT_SCHEMA}"));
            continue;
        }
        for k in ["identity", "route", "scope", "profile", "policies", "capabilities", "approval", "lifecycle"] {
            if !c.as_obj().is_some_and(|o| o.contains(k)) {
                errors.push(format!("{pfx} contract missing \"{k}\""));
            }
        }
        let identity = c.get("identity");
        if identity.truthy() && !identity.get("id").is_str(id) {
            errors.push(format!("{pfx} identity.id ({}) does not match directory", identity.get("id").js_string()));
        }
        let lifecycle = c.get("lifecycle");
        let st = if lifecycle.truthy() { lifecycle.get("status").clone() } else { lifecycle.clone() };
        if !is_status(&st) {
            errors.push(format!("{pfx} invalid status {}", st.js_string()));
            continue;
        }
        if let Some(ctx) = &ctx {
            if let Err(e) = check_task_config(ctx, root, c, &st, is_git, &pfx, &mut errors, &mut warnings) {
                errors.push(format!("{pfx} {}", e.message()));
            }
        }
        let sp = spec_problems(&task)?;
        if !sp.is_empty() {
            let target = if st.is_str("draft") || st.is_str("cancelled") { &mut warnings } else { &mut errors };
            target.extend(sp.iter().map(|p| format!("{pfx} {p}")));
        }
        let a = approval_state(&task)?;
        if a.required && (st.is_str("approved") || st.is_str("implementing") || st.is_str("verifying")) && !a.valid {
            errors.push(format!("{pfx} approval not valid while {}: {}", st.js_string(), a.reason.clone().unwrap_or_else(|| "undefined".into())));
        }
        if a.required && st.is_str("done") && !a.valid {
            warnings.push(format!("{pfx} contract changed after completion: {}", a.reason.clone().unwrap_or_else(|| "undefined".into())));
        }
        let ev = latest_run(&task);
        if st.is_str("done") {
            if !ev.truthy() {
                errors.push(format!("{pfx} done without evidence"));
            } else if !ev.get("result").is_str("pass") {
                errors.push(format!("{pfx} done but latest evidence is {}", ev.get("result").js_string()));
            }
            let history = c.p("lifecycle")?.p("history")?.iter_items("c.lifecycle.history")?;
            let done_at = history.iter().rev().find(|h| h.get("to").is_str("done")).cloned();
            if let Some(d) = done_at {
                if ev.truthy() && crate::value::js_gt(ev.get("at"), d.get("at")) {
                    warnings.push(format!("{pfx} evidence was re-run after completion"));
                }
            }
        }
        if st.is_str("verifying") && ev.truthy() && is_git && !same_candidate(ev.get("candidate"), &candidate(root)?) {
            warnings.push(format!("{pfx} code changed since the latest verification"));
        }
        if let Some(e) = &task.evidence {
            if e.truthy() && !e.get("schema").is_str(EVIDENCE_SCHEMA) {
                errors.push(format!("{pfx} evidence schema must be {EVIDENCE_SCHEMA}"));
            }
        }
    }
    let notes: Vec<String> = ctx.as_ref().map(|c| c.notes.clone()).unwrap_or_default();
    let mut human: Vec<String> = Vec::new();
    human.extend(errors.iter().map(|e| format!("✗ {e}")));
    human.extend(warnings.iter().map(|w| format!("! {w}")));
    human.extend(notes.iter().map(|n| format!("i {n}")));
    human.push(if errors.is_empty() {
        format!("ok — {} task(s) checked, {} warning(s)", ids.len(), warnings.len())
    } else {
        format!("{} error(s), {} warning(s)", errors.len(), warnings.len())
    });
    let failed = !errors.is_empty();
    let data = Obj::new()
        .with("ok", errors.is_empty())
        .with("errors", Value::from(errors))
        .with("warnings", Value::from(warnings))
        .with("notes", Value::from(notes))
        .with("tasks", ids.len());
    io.emit(&human.join("\n"), Value::Obj(data));
    Ok(if failed { 1 } else { 0 })
}

// ---------------------------------------------------------------------------

pub fn main(argv: &[String], out: &mut String) -> Result<i32> {
    let Args { mut positional, flags } = parse_args(argv);
    let cmd = if positional.is_empty() { None } else { Some(positional.remove(0)) };
    let help = flags.get("help").is_some_and(|v| v.truthy());
    let cmd = match cmd {
        Some(c) if !c.is_empty() && c != "help" && !help => c,
        _ => {
            out.push_str(HELP);
            out.push('\n');
            return Ok(0);
        }
    };
    let root_flag = flags.get("root").cloned().unwrap_or(Value::Undefined);
    let root = if root_flag.truthy() && !matches!(root_flag, Value::Bool(true)) {
        resolve(&[&root_flag.js_string()])
    } else {
        match find_repo_root(&cwd())? {
            Some(r) => r,
            None => cwd(),
        }
    };
    let mut io = Io { flags: &flags, out };
    match cmd.as_str() {
        "setup" => cmd_setup(&root, &mut io),
        "packs" => {
            let sub = positional.first().filter(|s| !s.is_empty()).cloned().unwrap_or_else(|| "status".into());
            cmd_packs(&root, &sub, &mut io)
        }
        "resolve" => cmd_resolve(&root, &mut io),
        "new" => cmd_new(&root, &mut io),
        "tasks" => cmd_tasks(&root, &mut io),
        "candidate" => {
            require_git(&root)?;
            let snapshot = candidate(&root)?;
            let human = format_candidate(&snapshot);
            io.emit(&human, snapshot);
            Ok(0)
        }
        "profile" => cmd_profile(&root, &positional, &mut io),
        "approve" => cmd_approve(&root, &positional, &mut io),
        "status" => cmd_status(&root, &positional, &mut io),
        "standards" => cmd_standards(&root, &positional, &mut io),
        "verify" => cmd_verify(&root, &positional, &mut io),
        "check" => cmd_check(&root, &positional, &mut io),
        _ => usage(format!("unknown command: {cmd}\n\n{HELP}")),
    }
}
