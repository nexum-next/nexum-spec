// Nexum Spec internal tool. Called by the plugin's Skills, never by end users directly.
// It only does what must not rest on an agent's say-so: resolving policy floors,
// digesting approved contracts, running verification commands, and checking state.

mod commands;
mod config;
mod error;
mod spec;
mod task;
mod util;
mod value;
mod yaml;

use std::io::Write;

use error::Error;

fn main() {
    let argv: Vec<String> = std::env::args_os().skip(1).map(|a| a.to_string_lossy().into_owned()).collect();
    let mut out = String::new();
    let result = commands::main(&argv, &mut out);
    let stdout = std::io::stdout();
    let mut lock = stdout.lock();
    let _ = lock.write_all(out.as_bytes());
    let _ = lock.flush();
    let code = match result {
        Ok(code) => code,
        Err(e) => {
            let mut msg = format!("nexum: {}\n", e.message());
            if let Error::Guard(_, details) = &e {
                for d in details {
                    msg.push_str(&format!("  - {d}\n"));
                }
            }
            let _ = std::io::stderr().write_all(msg.as_bytes());
            match e {
                Error::Usage(_) => 2,
                Error::Guard(..) => 3,
                Error::Other(_) | Error::Type(_) => 1,
            }
        }
    };
    std::process::exit(code);
}
