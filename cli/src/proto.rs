//! Request/response envelope of the v1 protocol (docs/protocol.md).

use crate::error::{Error, Result};
use crate::util::{js_trim, read_text, resolve};
use crate::value::{parse_json, to_json, Obj, Value};

pub struct Request {
    pub v: Value,
}

impl Request {
    pub fn get(&self, k: &str) -> &Value {
        self.v.get(k)
    }
    pub fn str(&self, k: &str) -> Option<String> {
        match self.v.get(k) {
            Value::Str(s) if !s.is_empty() => Some(s.clone()),
            _ => None,
        }
    }
    pub fn bool(&self, k: &str) -> bool {
        matches!(self.v.get(k), Value::Bool(true))
    }
    pub fn cwd(&self) -> String {
        match self.str("cwd") {
            Some(c) => resolve(&[&c]),
            None => crate::util::cwd(),
        }
    }
    pub fn strings(&self, k: &str) -> Result<Vec<String>> {
        match self.v.get(k) {
            Value::Undefined | Value::Null => Ok(Vec::new()),
            Value::Arr(a) => a
                .iter()
                .map(|x| x.as_str().map(String::from).ok_or_else(|| Error::Usage(format!("{k} must be a list of strings"))))
                .collect(),
            _ => Err(Error::Usage(format!("{k} must be a list of strings"))),
        }
    }
    /// Reject unknown top-level fields.
    pub fn allow(&self, keys: &[&str]) -> Result<()> {
        if let Some(o) = self.v.as_obj() {
            for k in o.keys() {
                if k != "version" && k != "cwd" && !keys.contains(&k.as_str()) {
                    return Err(Error::Usage(format!(
                        "unknown request field {k:?} (expected {})",
                        std::iter::once("version").chain(std::iter::once("cwd")).chain(keys.iter().copied()).collect::<Vec<_>>().join(", ")
                    )));
                }
            }
        }
        Ok(())
    }
}

/// Reject unknown fields of a nested object.
pub fn allow_keys(v: &Value, what: &str, keys: &[&str]) -> Result<()> {
    match v {
        Value::Obj(o) => {
            for k in o.keys() {
                if !keys.contains(&k.as_str()) {
                    return Err(Error::Usage(format!("unknown field {what}.{k} (expected {})", keys.join(", "))));
                }
            }
            Ok(())
        }
        _ => Err(Error::Usage(format!("{what} must be an object"))),
    }
}

pub fn parse_request(args: &[String]) -> Result<Request> {
    let mut text: Option<String> = None;
    let mut i = 0;
    while i < args.len() {
        let a = &args[i];
        let (flag, inline) = match a.split_once('=') {
            Some((f, v)) if f.starts_with("--") => (f.to_string(), Some(v.to_string())),
            _ => (a.clone(), None),
        };
        let mut value = || -> Result<String> {
            if let Some(v) = inline.clone() {
                return Ok(v);
            }
            i += 1;
            args.get(i).cloned().ok_or_else(|| Error::Usage(format!("{flag} needs a value")))
        };
        match flag.as_str() {
            "--input" => {
                let src = value()?;
                let t = if src == "-" {
                    let mut s = String::new();
                    std::io::Read::read_to_string(&mut std::io::stdin(), &mut s).map_err(|e| Error::Usage(format!("cannot read stdin: {e}")))?;
                    s
                } else {
                    read_text(&src).map_err(|e| Error::Usage(format!("--input: {}", e.message())))?
                };
                text = Some(t);
            }
            "--json" => text = Some(value()?),
            other => return Err(Error::Usage(format!("unknown argument {other:?}; pass the request with --input FILE, --input - or --json TEXT"))),
        }
        i += 1;
    }
    let v = match text {
        None => Value::Obj(Obj::new()),
        Some(t) if js_trim(&t).is_empty() => Value::Obj(Obj::new()),
        Some(t) => parse_json(&t).map_err(|m| Error::Usage(format!("request is not valid JSON: {m}")))?,
    };
    if !matches!(v, Value::Obj(_)) {
        return Err(Error::Usage("the request must be a JSON object".into()));
    }
    match v.get("version") {
        Value::Undefined => {}
        Value::Num(n) if *n == 1.0 => {}
        other => return Err(Error::Usage(format!("unsupported protocol version {}; this Core speaks version 1", other.js_string()))),
    }
    Ok(Request { v })
}

pub fn ok_response(command: &str, result: Value, warnings: &[String]) -> String {
    let o = Obj::new()
        .with("kind", "nexum.response")
        .with("version", 1i64)
        .with("command", command)
        .with("ok", true)
        .with("result", result)
        .with("warnings", Value::from(warnings.to_vec()));
    to_json(&Value::Obj(o)) + "\n"
}

pub fn error_response(command: &str, e: &Error, warnings: &[String]) -> String {
    let err = Obj::new().with("code", e.code()).with("message", e.message()).with("details", e.details());
    let o = Obj::new()
        .with("kind", "nexum.response")
        .with("version", 1i64)
        .with("command", command)
        .with("ok", false)
        .with("error", Value::Obj(err))
        .with("warnings", Value::from(warnings.to_vec()));
    to_json(&Value::Obj(o)) + "\n"
}
