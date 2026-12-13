//! Zero-spelling repository onboarding (`nexum init [--claude] [--codex] [--all] [--dry-run] [--force] [--json]`):
//! Configures Claude Code lifecycle hooks (`.claude/settings.json`) and/or Codex/universal agent
//! guidance (`AGENTS.md`) idempotently so team members get automatic Context + Eval without
//! having to remember or spell `nexum`.

use crate::error::{Error, Result};
use crate::proto;
use crate::store;
use crate::util::{cwd, exists, find_repo_root, io_err, join, mkdir_p, read_text};
use crate::value::{parse_json, to_json, Obj, Value};

const USAGE: &str = "nexum init [--claude] [--codex] [--all] [--dry-run] [--force] [--json]";

const AGENTS_START: &str = "<!-- nexum-spec:start -->";
const AGENTS_END: &str = "<!-- nexum-spec:end -->";
const AGENTS_BLOCK: &str = "<!-- nexum-spec:start -->\n## Nexum Spec (Team Context & Eval)\n\n- Before making code changes, load team invariants and risk hints: `nexum context --paths <files> --query \"<task summary>\"` (or use `/lite`, `/full`, `/spec` / `$lite`, `$full`, `$spec`).\n- Follow your native workflow (Lite SDD) unless a matched high-risk policy or the user requests Superpowers (Full SDD).\n- Before handover, record verification evidence: `nexum eval` (optionally pass `--check test=\"<cmd>\"` if `.harness/config.yaml` has no `checks:`).\n<!-- nexum-spec:end -->\n";

struct InitArgs {
    claude: bool,
    codex: bool,
    dry_run: bool,
    force: bool,
    json: bool,
    help: bool,
}

fn parse_args(args: &[String]) -> Result<InitArgs> {
    let mut out = InitArgs { claude: false, codex: false, dry_run: false, force: false, json: false, help: false };
    for a in args {
        match a.as_str() {
            "-h" | "--help" | "help" => {
                out.help = true;
                return Ok(out);
            }
            "--claude" => out.claude = true,
            "--codex" => out.codex = true,
            "--all" => {
                out.claude = true;
                out.codex = true;
            }
            "--dry-run" => out.dry_run = true,
            "--force" => out.force = true,
            "--json" => out.json = true,
            other => return Err(Error::Usage(format!("unknown argument {other:?}\n{USAGE}"))),
        }
    }
    if !out.claude && !out.codex {
        out.claude = true;
        out.codex = true;
    }
    Ok(out)
}

fn hook_entry(matcher: Option<&str>, command: &str) -> Value {
    let hook = Value::Obj(Obj::new().with("type", "command").with("command", command));
    let mut entry = Obj::new();
    if let Some(m) = matcher {
        entry.set("matcher", Value::from(m));
    }
    entry.set("hooks", Value::Arr(vec![hook]));
    Value::Obj(entry)
}

fn event_has_command(arr: &[Value], needle: &str) -> bool {
    arr.iter().any(|entry| {
        entry
            .get("hooks")
            .as_arr()
            .is_some_and(|hooks| hooks.iter().any(|h| h.get("command").as_str().is_some_and(|c| c.contains(needle))))
    })
}

fn ensure_claude_hooks(home: &str, dry_run: bool, force: bool) -> Result<(&'static str, String)> {
    let path = join(&[home, ".claude", "settings.json"]);
    let mut root = if exists(&path) {
        let text = read_text(&path)?;
        let parsed = parse_json(&text).map_err(|e| Error::Usage(format!(".claude/settings.json is not valid JSON: {e}")))?;
        match parsed {
            Value::Obj(o) => o,
            _ => return Err(Error::Usage(".claude/settings.json must contain a JSON object".into())),
        }
    } else {
        Obj::new()
    };

    let existed = exists(&path);
    let mut hooks_obj = match root.get("hooks").cloned() {
        Some(Value::Obj(o)) => o,
        Some(_) => return Err(Error::Usage(".claude/settings.json: `hooks` must be a JSON object".into())),
        None => Obj::new(),
    };

    let specs: &[(&str, Option<&str>, &str, &str)] = &[
        ("SessionStart", None, "${NEXUM_BIN:-nexum} hook session-start --budget 1200", "hook session-start"),
        ("PreToolUse", Some("Read|Edit|Write"), "${NEXUM_BIN:-nexum} hook pre-tool-use --budget 800", "hook pre-tool-use"),
        ("Stop", None, "${NEXUM_BIN:-nexum} hook stop", "hook stop"),
    ];

    let mut changed = false;
    for (event, matcher, cmd, needle) in specs {
        let mut list = match hooks_obj.get(event).cloned() {
            Some(Value::Arr(a)) => a,
            Some(_) => return Err(Error::Usage(format!(".claude/settings.json: `hooks.{event}` must be an array"))),
            None => Vec::new(),
        };
        if force {
            let before = list.len();
            list.retain(|entry| {
                !entry
                    .get("hooks")
                    .as_arr()
                    .is_some_and(|hooks| hooks.iter().any(|h| h.get("command").as_str().is_some_and(|c| c.contains(needle))))
            });
            if list.len() != before {
                changed = true;
            }
        }
        if !event_has_command(&list, needle) {
            list.push(hook_entry(*matcher, cmd));
            changed = true;
        }
        hooks_obj.set(*event, Value::Arr(list));
    }

    let action = if !existed {
        "create"
    } else if changed {
        "update"
    } else {
        "keep"
    };

    if !dry_run && action != "keep" {
        root.set("hooks", Value::Obj(hooks_obj));
        let dir = join(&[home, ".claude"]);
        mkdir_p(&dir).map_err(|e| io_err(e, "mkdir", &dir))?;
        let body = format!("{}\n", to_json(&Value::Obj(root)));
        store::write_atomic(&path, &body)?;
    }

    Ok((action, ".claude/settings.json".into()))
}

fn ensure_agents_md(home: &str, dry_run: bool, force: bool) -> Result<(&'static str, String)> {
    let path = join(&[home, "AGENTS.md"]);
    if !exists(&path) {
        if !dry_run {
            store::write_atomic(&path, AGENTS_BLOCK)?;
        }
        return Ok(("create", "AGENTS.md".into()));
    }
    let existing = read_text(&path)?;
    if let (Some(start), Some(end)) = (existing.find(AGENTS_START), existing.find(AGENTS_END)) {
        if end > start {
            if !force {
                return Ok(("keep", "AGENTS.md".into()));
            }
            let after_end = end + AGENTS_END.len();
            let tail = existing[after_end..].strip_prefix('\n').unwrap_or(&existing[after_end..]);
            let updated = format!("{}{}{}", &existing[..start], AGENTS_BLOCK, tail);
            if updated == existing {
                return Ok(("keep", "AGENTS.md".into()));
            }
            if !dry_run {
                store::write_atomic(&path, &updated)?;
            }
            return Ok(("update", "AGENTS.md".into()));
        }
    }
    let mut updated = existing;
    if !updated.ends_with('\n') {
        updated.push('\n');
    }
    if !updated.ends_with("\n\n") {
        updated.push('\n');
    }
    updated.push_str(AGENTS_BLOCK);
    if !dry_run {
        store::write_atomic(&path, &updated)?;
    }
    Ok(("update", "AGENTS.md".into()))
}

fn execute(a: &InitArgs) -> Result<(String, Obj)> {
    let c = cwd();
    let home = find_repo_root(&c)?.ok_or_else(|| Error::Usage(format!("{c} is not inside a git repository")))?;
    let mut changes: Vec<Value> = Vec::new();
    let mut lines: Vec<String> = vec![format!(
        "Nexum Init ({}{}):",
        home,
        if a.dry_run { ", dry-run" } else { "" }
    )];

    if a.claude {
        let (action, file) = ensure_claude_hooks(&home, a.dry_run, a.force)?;
        changes.push(Value::Obj(Obj::new().with("target", "claude").with("file", file.as_str()).with("action", action)));
        lines.push(format!("  - [{action}] {file} (Claude Code SessionStart / PreToolUse / Stop hooks)"));
    }
    if a.codex {
        let (action, file) = ensure_agents_md(&home, a.dry_run, a.force)?;
        changes.push(Value::Obj(Obj::new().with("target", "codex").with("file", file.as_str()).with("action", action)));
        lines.push(format!("  - [{action}] {file} (Codex & universal agent Context + Eval guidance)"));
    }
    if !a.dry_run {
        store::ensure_gitignore(&home)?;
    }

    lines.push(String::new());
    lines.push("Next: talk to your coding agent normally (zero spelling required) — or invoke `/lite`, `/full`, `/spec` (`$lite`, `$full`, `$spec`).".into());

    let data = Obj::new()
        .with("root", home.as_str())
        .with("dry_run", a.dry_run)
        .with("changes", Value::Arr(changes));
    Ok((format!("{}\n", lines.join("\n")), data))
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
        Ok((_, data)) if json => (proto::ok_response("init", Value::Obj(data), &[]), 0),
        Ok((text, _)) => (text, 0),
        Err(e) if json => (proto::error_response("init", &e, &[]), e.exit_code()),
        Err(e) => (format!("error: {}\n", e.message()), e.exit_code()),
    }
}
