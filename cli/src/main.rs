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

use std::io::Write;

use error::Error;

const COMMANDS: &[&str] =
    &["setup", "discover", "prepare", "register", "record", "verify", "resume", "finalize", "check", "convert", "digest", "version"];

fn main() {
    let argv: Vec<String> = std::env::args_os().skip(1).map(|a| a.to_string_lossy().into_owned()).collect();
    let command = argv.first().cloned().unwrap_or_default();
    let (text, code) = run(&command, &argv[argv.len().min(1)..]);
    let mut stdout = std::io::stdout().lock();
    let _ = stdout.write_all(text.as_bytes());
    let _ = stdout.flush();
    std::process::exit(code);
}

fn run(command: &str, args: &[String]) -> (String, i32) {
    if command.is_empty() || command == "help" || command == "--help" || command == "-h" {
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
