// Nexum Spec Core. One binary for the plugin's Skills and for Nexum Coding Harness: every call
// is a subcommand with a versioned JSON request and response (docs/protocol.md, contracts/).

mod anchor;
mod assets;
mod cmds;
mod context;
mod error;
mod eval;
mod hook;
mod ids;
mod init;
mod lint;
mod profiles;
mod proto;
mod repo;
#[allow(dead_code)]
mod spec;
mod store;
#[allow(dead_code)]
mod util;
#[allow(dead_code)]
mod value;
mod verbs;
#[allow(dead_code)]
mod yaml;

use std::io::{IsTerminal, Write};

use error::Error;

const COMMANDS: &[&str] =
    &["setup", "discover", "prepare", "register", "record", "verify", "resume", "finalize", "check", "convert", "digest", "version"];

fn extract_global_flags(argv: &[String]) -> Result<(Vec<String>, Option<String>, Option<String>), Error> {
    let mut rest = Vec::with_capacity(argv.len());
    let mut config: Option<String> = None;
    let mut state_dir: Option<String> = None;
    let mut i = 0;
    while i < argv.len() {
        let arg = argv[i].as_str();
        if arg == "--" {
            rest.extend_from_slice(&argv[i..]);
            break;
        }
        if arg == "--config" {
            i += 1;
            let v = argv.get(i).ok_or_else(|| Error::Usage("--config requires a file path".into()))?;
            config = Some(util::resolve(&[&util::cwd(), v]));
            i += 1;
            continue;
        }
        if let Some(v) = arg.strip_prefix("--config=") {
            if v.is_empty() {
                return Err(Error::Usage("--config requires a file path".into()));
            }
            config = Some(util::resolve(&[&util::cwd(), v]));
            i += 1;
            continue;
        }
        if arg == "--state-dir" {
            i += 1;
            let v = argv.get(i).ok_or_else(|| Error::Usage("--state-dir requires a directory path".into()))?;
            state_dir = Some(util::resolve(&[&util::cwd(), v]));
            i += 1;
            continue;
        }
        if let Some(v) = arg.strip_prefix("--state-dir=") {
            if v.is_empty() {
                return Err(Error::Usage("--state-dir requires a directory path".into()));
            }
            state_dir = Some(util::resolve(&[&util::cwd(), v]));
            i += 1;
            continue;
        }
        // Preserve flags that take a single opaque value so values like `--query "--config"` are never intercepted.
        if matches!(arg, "--json" | "--input" | "--query" | "--note" | "--title" | "--check" | "--artifact" | "--mode" | "--sdd" | "--task" | "--by" | "--approved-by" | "--review" | "--budget") {
            rest.push(argv[i].clone());
            // For `--json` on context/eval/summary/policy it can be a boolean flag, so only skip next if it's not a known flag
            if arg != "--json" || (i + 1 < argv.len() && !argv[i + 1].starts_with("--")) {
                if i + 1 < argv.len() {
                    i += 1;
                    rest.push(argv[i].clone());
                }
            }
            i += 1;
            continue;
        }
        rest.push(argv[i].clone());
        i += 1;
    }
    Ok((rest, config, state_dir))
}

fn main() {
    let raw_argv: Vec<String> = std::env::args_os().skip(1).map(|a| a.to_string_lossy().into_owned()).collect();
    let (argv, cfg_override, state_override) = match extract_global_flags(&raw_argv) {
        Ok(v) => v,
        Err(e) => {
            let mut stdout = std::io::stdout().lock();
            let _ = stdout.write_all(proto::error_response("cli", &e, &[]).as_bytes());
            let _ = stdout.flush();
            std::process::exit(e.exit_code());
        }
    };
    assets::set_config_override(cfg_override);
    store::set_state_dir_override(state_override);
    let command = argv.first().cloned().unwrap_or_default();
    let (text, code) = run(&command, &argv[argv.len().min(1)..]);
    let mut stdout = std::io::stdout().lock();
    let _ = stdout.write_all(text.as_bytes());
    let _ = stdout.flush();
    std::process::exit(code);
}

fn human_help_text() -> String {
    format!(
        "\
Nexum Spec Core (protocol v1)

USAGE:
  nexum <command> [options]

QUICKSTART (HUMAN / DEVELOPER):
  nexum init                          Initialize .nexum/ starter rules & policy in this repo
  nexum context --mode preflight      Inspect matched rules, skills, and policy checks
  nexum task start --title \"...\"      Start a tracked SDD task in .harness/tasks/
  nexum eval                          Run local rule & check evaluation on changed files
  nexum summary                       Print concise delivery & verification summary

ADVANCED / AGENT COMMANDS:
  assets lint                         Validate engineering rules, skills, and policy YAML
  policy explain                      Explain which policy rules match a file set
  hook session-start|pre-tool-use|stop  IDE/Agent hook entrypoints
  <json-command> [--json TEXT]        Protocol v1 JSON verbs:
                                      {}

GLOBAL FLAGS:
  --config <path>                     Override config file path
  --state-dir <dir>                   Override local state directory
  --json                              Force protocol v1 JSON output (default when piped)

Docs: docs/protocol.md · contracts/
",
        COMMANDS.join(", ")
    )
}

fn run(command: &str, args: &[String]) -> (String, i32) {
    if command.is_empty() || command == "help" || command == "--help" || command == "-h" {
        let want_json = args.iter().any(|a| a == "--json");
        if !want_json && std::io::stdout().is_terminal() {
            return (human_help_text(), 0);
        }
        let r = value::Value::Obj(
            value::Obj::new()
                .with("usage", "nexum init | context|eval|summary | hook session-start|pre-tool-use|stop | assets lint | policy explain | task start|decide|verify|done|resume | <json-command> [--json TEXT]")
                .with("commands", value::Value::from(COMMANDS.iter().map(|s| s.to_string()).collect::<Vec<_>>()))
                .with("protocol", 1i64)
                .with("docs", "docs/protocol.md, contracts/"),
        );
        return (proto::ok_response("help", r, &[]), 0);
    }
    match command {
        "init" => return init::run(args),
        "context" => return context::run(args),
        "eval" => return eval::run_eval(args),
        "summary" => return eval::run_summary(args),
        "hook" => return hook::run(args),
        "assets" => return lint::run_assets(args),
        "policy" => return lint::run_policy(args),
        "task" => return verbs::run(args),
        _ => {}
    }
    if !COMMANDS.contains(&command) {
        let e = Error::Usage(format!("unknown command {command:?} (commands: {})", COMMANDS.join(", ")));
        return (proto::error_response(command, &e, &[]), e.exit_code());
    }
    let result = proto::parse_request(args).and_then(|req| match command {
        "setup" => cmds::setup(&req),
        "discover" => cmds::discover(&req),
        "prepare" => cmds::prepare(&req),
        "register" => cmds::register(&req),
        "record" => cmds::record(&req),
        "verify" => cmds::verify(&req),
        "resume" => cmds::resume(&req),
        "finalize" => cmds::finalize(&req),
        "check" => cmds::check(&req),
        "convert" => cmds::convert(&req),
        "digest" => cmds::digest(&req),
        _ => cmds::version(&req),
    });
    match result {
        Ok(o) => (proto::ok_response(command, o.result, &o.warnings), 0),
        Err(e) => (proto::error_response(command, &e, &[]), e.exit_code()),
    }
}
