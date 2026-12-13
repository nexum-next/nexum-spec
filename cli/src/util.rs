//! Helpers that mirror the Node.js built-ins the original tool used (path, fs, child_process,
//! String.prototype.trim, localeCompare, …) closely enough to keep output byte-identical.

use std::cmp::Ordering;
use std::collections::HashMap;
use std::fs;
use std::io;
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::OnceLock;

use sha2::{Digest, Sha256};
use unicode_normalization::UnicodeNormalization;

use crate::error::{Error, Result};
use crate::value::{to_json, Map, Value};

// ---- ECMAScript whitespace ------------------------------------------------------------------

/// The ECMAScript `\s` set (WhiteSpace + LineTerminator), also what `String#trim` removes.
pub fn is_ws(c: char) -> bool {
    matches!(
        c,
        '\t' | '\n' | '\u{0b}' | '\u{0c}' | '\r' | ' ' | '\u{a0}' | '\u{1680}' | '\u{2000}'..='\u{200a}'
            | '\u{2028}' | '\u{2029}' | '\u{202f}' | '\u{205f}' | '\u{3000}' | '\u{feff}'
    )
}

/// ECMAScript LineTerminator (what `.` does not match, and where `^`/`$` match with /m).
pub fn is_lt(c: char) -> bool {
    matches!(c, '\n' | '\r' | '\u{2028}' | '\u{2029}')
}

pub fn js_trim(s: &str) -> &str {
    s.trim_matches(is_ws)
}
pub fn js_trim_end(s: &str) -> &str {
    s.trim_end_matches(is_ws)
}
pub fn js_trim_start(s: &str) -> &str {
    s.trim_start_matches(is_ws)
}

/// Regex fragment for the ECMAScript `\s` class.
pub const WS: &str = r"[\t\n\x0B\x0C\r \x{A0}\x{1680}\x{2000}-\x{200A}\x{2028}\x{2029}\x{202F}\x{205F}\x{3000}\x{FEFF}]";
/// Regex fragment for the ECMAScript `.` (no dotAll).
pub const DOT: &str = r"[^\n\r\x{2028}\x{2029}]";

pub fn utf16_len(s: &str) -> usize {
    s.encode_utf16().count()
}

pub fn pad_end(s: &str, n: usize) -> String {
    let len = utf16_len(s);
    let mut out = s.to_string();
    for _ in len..n {
        out.push(' ');
    }
    out
}

pub fn pad_start(s: &str, n: usize) -> String {
    let len = utf16_len(s);
    let mut out = String::new();
    for _ in len..n {
        out.push(' ');
    }
    out.push_str(s);
    out
}

/// `s.slice(0, n)` for ASCII-ish strings (digests, commit ids).
pub fn slice_start(s: &str, n: usize) -> String {
    let units: Vec<u16> = s.encode_utf16().take(n).collect();
    String::from_utf16_lossy(&units)
}

// ---- path (POSIX semantics of Node's `path`) --------------------------------------------------

fn to_slash(p: &str) -> String {
    if cfg!(windows) {
        p.replace('\\', "/")
    } else {
        p.to_string()
    }
}

fn is_abs(p: &str) -> bool {
    if p.starts_with('/') {
        return true;
    }
    if cfg!(windows) {
        let b = p.as_bytes();
        return b.len() >= 2 && b[1] == b':' && b[0].is_ascii_alphabetic();
    }
    false
}

fn split_root(p: &str) -> (String, &str) {
    if p.starts_with('/') {
        return ("/".into(), &p[1..]);
    }
    if cfg!(windows) && is_abs(p) {
        let rest = &p[2..];
        return (format!("{}/", &p[..2]), rest.trim_start_matches('/'));
    }
    (String::new(), p)
}

pub fn normalize(p: &str) -> String {
    let p = to_slash(p);
    if p.is_empty() {
        return ".".into();
    }
    let (root, rest) = split_root(&p);
    let trailing = p.ends_with('/');
    let mut stack: Vec<&str> = Vec::new();
    for seg in rest.split('/') {
        match seg {
            "" | "." => {}
            ".." => {
                if matches!(stack.last(), Some(s) if *s != "..") {
                    stack.pop();
                } else if root.is_empty() {
                    stack.push("..");
                }
            }
            s => stack.push(s),
        }
    }
    let mut out = stack.join("/");
    if out.is_empty() {
        if !root.is_empty() {
            return root;
        }
        return if trailing { "./".into() } else { ".".into() };
    }
    if trailing {
        out.push('/');
    }
    format!("{root}{out}")
}

pub fn join(parts: &[&str]) -> String {
    let joined: Vec<&str> = parts.iter().copied().filter(|p| !p.is_empty()).collect();
    if joined.is_empty() {
        return ".".into();
    }
    normalize(&joined.join("/"))
}

pub fn cwd() -> String {
    std::env::current_dir().map(|p| to_slash(&p.to_string_lossy())).unwrap_or_else(|_| ".".into())
}

pub fn resolve(parts: &[&str]) -> String {
    let mut acc = String::new();
    for p in parts.iter().rev() {
        if p.is_empty() {
            continue;
        }
        acc = if acc.is_empty() { p.to_string() } else { format!("{p}/{acc}") };
        if is_abs(&to_slash(p)) {
            break;
        }
    }
    if !is_abs(&to_slash(&acc)) {
        acc = if acc.is_empty() { cwd() } else { format!("{}/{}", cwd(), acc) };
    }
    let n = normalize(&acc);
    let (root, _) = split_root(&n);
    if n.len() > root.len() && n.ends_with('/') {
        n[..n.len() - 1].to_string()
    } else {
        n
    }
}

pub fn relative(from: &str, to: &str) -> String {
    let from = resolve(&[from]);
    let to = resolve(&[to]);
    if from == to {
        return String::new();
    }
    let (fr, frest) = split_root(&from);
    let (tr, trest) = split_root(&to);
    if fr != tr {
        return to;
    }
    let fc: Vec<&str> = frest.split('/').filter(|s| !s.is_empty()).collect();
    let tc: Vec<&str> = trest.split('/').filter(|s| !s.is_empty()).collect();
    let mut i = 0;
    while i < fc.len() && i < tc.len() && fc[i] == tc[i] {
        i += 1;
    }
    let mut out: Vec<&str> = vec![".."; fc.len() - i];
    out.extend_from_slice(&tc[i..]);
    out.join("/")
}

pub fn basename(p: &str) -> String {
    let p = to_slash(p);
    let t = p.trim_end_matches('/');
    t.rsplit('/').next().unwrap_or("").to_string()
}

pub fn dirname(p: &str) -> String {
    let p = to_slash(p);
    let t = p.trim_end_matches('/');
    match t.rfind('/') {
        Some(0) => "/".into(),
        Some(i) => t[..i].to_string(),
        None => ".".into(),
    }
}

// ---- fs -------------------------------------------------------------------------------------

/// Node-style error text, e.g. "ENOENT: no such file or directory, open '/x'".
pub fn io_message(e: &io::Error, syscall: &str, path: &str) -> String {
    let (code, desc) = match e.raw_os_error() {
        Some(2) => ("ENOENT", "no such file or directory"),
        Some(13) => ("EACCES", "permission denied"),
        Some(1) => ("EPERM", "operation not permitted"),
        Some(21) => return "EISDIR: illegal operation on a directory, read".into(),
        Some(20) => ("ENOTDIR", "not a directory"),
        Some(17) => ("EEXIST", "file already exists"),
        Some(30) => ("EROFS", "read-only file system"),
        _ => match e.kind() {
            io::ErrorKind::NotFound => ("ENOENT", "no such file or directory"),
            io::ErrorKind::PermissionDenied => ("EACCES", "permission denied"),
            io::ErrorKind::AlreadyExists => ("EEXIST", "file already exists"),
            _ => return format!("{e}, {syscall} '{path}'"),
        },
    };
    format!("{code}: {desc}, {syscall} '{path}'")
}

pub fn io_err(e: io::Error, syscall: &str, path: &str) -> Error {
    Error::Other(io_message(&e, syscall, path))
}

pub fn is_denied(e: &io::Error) -> bool {
    matches!(e.raw_os_error(), Some(1) | Some(13) | Some(30)) && cfg!(unix)
        || matches!(e.kind(), io::ErrorKind::PermissionDenied | io::ErrorKind::ReadOnlyFilesystem)
}

pub fn exists(p: &str) -> bool {
    Path::new(p).exists()
}

pub fn read_bytes(p: &str) -> Result<Vec<u8>> {
    fs::read(p).map_err(|e| io_err(e, "open", p))
}

/// `fs.readFileSync(p, 'utf8')`: invalid UTF-8 becomes U+FFFD, a BOM is kept.
pub fn read_text(p: &str) -> Result<String> {
    Ok(String::from_utf8_lossy(&read_bytes(p)?).into_owned())
}

pub fn read_json(p: &str) -> Result<Value> {
    let text = read_text(p)?;
    crate::value::parse_json(&text).map_err(Error::Other)
}

pub fn mkdir_p(p: &str) -> io::Result<()> {
    fs::create_dir_all(p)
}

pub fn write_text(p: &str, text: &str) -> Result<()> {
    write_text_io(p, text).map_err(|(e, sys, path)| io_err(e, sys, &path))
}

pub fn write_text_io(p: &str, text: &str) -> std::result::Result<(), (io::Error, &'static str, String)> {
    let d = dirname(p);
    mkdir_p(&d).map_err(|e| (e, "mkdir", d.clone()))?;
    fs::write(p, text).map_err(|e| (e, "open", p.to_string()))
}

pub fn write_json(p: &str, v: &Value) -> Result<()> {
    write_text(p, &(to_json(v) + "\n"))
}

pub struct DirEntry {
    pub name: String,
    pub is_dir: bool,
}

/// `fs.readdirSync(dir, { withFileTypes: true })`: libuv returns entries sorted by name bytes.
pub fn read_dir(dir: &str) -> io::Result<Vec<DirEntry>> {
    let mut items: Vec<(Vec<u8>, DirEntry)> = Vec::new();
    for e in fs::read_dir(dir)? {
        let e = e?;
        let name_os = e.file_name();
        let bytes = name_os.as_encoded_bytes().to_vec();
        let is_dir = e.file_type().map(|t| t.is_dir()).unwrap_or(false);
        items.push((bytes, DirEntry { name: name_os.to_string_lossy().into_owned(), is_dir }));
    }
    items.sort_by(|a, b| a.0.cmp(&b.0));
    Ok(items.into_iter().map(|(_, e)| e).collect())
}

pub fn read_dir_names(dir: &str) -> Result<Vec<String>> {
    Ok(read_dir(dir).map_err(|e| io_err(e, "scandir", dir))?.into_iter().map(|e| e.name).collect())
}

/// `fs.rmSync(p, { recursive: true, force: true })`
pub fn rm_rf(p: &str) -> io::Result<()> {
    let path = Path::new(p);
    match fs::symlink_metadata(path) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e),
        Ok(m) if m.is_dir() => fs::remove_dir_all(path),
        Ok(_) => fs::remove_file(path),
    }
}

/// `fs.cpSync(src, dest, { recursive: true })`
pub fn cp_r(src: &str, dest: &str) -> io::Result<()> {
    let meta = fs::symlink_metadata(src)?;
    cp_inner(src, dest, meta)
}

fn cp_inner(src: &str, dest: &str, meta: fs::Metadata) -> io::Result<()> {
    if meta.file_type().is_symlink() {
        return copy_symlink(src, dest);
    }
    if meta.is_dir() {
        fs::create_dir_all(dest)?;
        for e in read_dir(src)? {
            let from = join(&[src, &e.name]);
            let m = fs::symlink_metadata(&from)?;
            cp_inner(&from, &join(&[dest, &e.name]), m)?;
        }
        fs::set_permissions(dest, meta.permissions())?;
        Ok(())
    } else {
        if let Some(parent) = Path::new(dest).parent() {
            fs::create_dir_all(parent)?;
        }
        fs::copy(src, dest).map(|_| ())
    }
}

#[cfg(unix)]
fn copy_symlink(src: &str, dest: &str) -> io::Result<()> {
    let target = fs::read_link(src)?;
    let target = if target.is_absolute() {
        target
    } else {
        Path::new(&resolve(&[&dirname(src), &target.to_string_lossy()])).to_path_buf()
    };
    let _ = fs::remove_file(dest);
    std::os::unix::fs::symlink(target, dest)
}

#[cfg(not(unix))]
fn copy_symlink(src: &str, dest: &str) -> io::Result<()> {
    fs::copy(src, dest).map(|_| ())
}

// ---- plugin root and version ----------------------------------------------------------------

static PLUGIN_ROOT: OnceLock<std::result::Result<String, String>> = OnceLock::new();

/// The plugin directory: the nearest ancestor of the executable that holds
/// `starter-pack/rules` and `package.json` (bin/nexum-<target> or cli/target/<profile>/nexum).
pub fn plugin_root() -> Result<String> {
    PLUGIN_ROOT
        .get_or_init(|| {
            if let Ok(env_root) = std::env::var("NEXUM_SPEC_PLUGIN_ROOT") {
                let candidate = Path::new(&env_root);
                if candidate.join("starter-pack").join("rules").is_dir() && candidate.join("package.json").is_file() {
                    let resolved = fs::canonicalize(candidate).unwrap_or_else(|_| candidate.to_path_buf());
                    let s = to_slash(&resolved.to_string_lossy());
                    #[cfg(windows)]
                    let s = s.trim_start_matches("//?/").to_string();
                    return Ok(s);
                }
            }
            let exe = std::env::current_exe().map_err(|e| format!("cannot locate the executable: {e}"))?;
            let exe = fs::canonicalize(&exe).unwrap_or(exe);
            for dir in exe.ancestors().skip(1) {
                if dir.join("starter-pack").join("rules").is_dir() && dir.join("package.json").is_file() {
                    let s = to_slash(&dir.to_string_lossy());
                    #[cfg(windows)]
                    let s = s.trim_start_matches("//?/").to_string();
                    return Ok(s);
                }
            }
            Err(format!(
                "cannot find the nexum-spec plugin files (starter-pack/rules, package.json) above {}",
                exe.display()
            ))
        })
        .clone()
        .map_err(Error::Other)
}

static TOOL_ID: OnceLock<std::result::Result<String, String>> = OnceLock::new();

/// `nexum-spec@<version>`, with the version read from the plugin's package.json at run time.
pub fn tool_id() -> Result<String> {
    TOOL_ID
        .get_or_init(|| {
            let root = plugin_root().map_err(|e| e.to_string())?;
            let p = join(&[&root, "package.json"]);
            let v = read_json(&p).map_err(|e| e.to_string())?;
            Ok(format!("nexum-spec@{}", v.get("version").js_string()))
        })
        .clone()
        .map_err(Error::Other)
}

// ---- time -------------------------------------------------------------------------------------

pub fn now_iso() -> String {
    match std::env::var("NEXUM_NOW") {
        Ok(v) if !v.is_empty() => v,
        _ => chrono::Utc::now().format("%Y-%m-%dT%H:%M:%S%.3fZ").to_string(),
    }
}

/// `new Date(iso)` followed by local getFullYear/getMonth/getDate, as YYYYMMDD.
pub fn local_date_stamp(iso: &str) -> String {
    use chrono::{DateTime, Local, NaiveDate, NaiveDateTime, TimeZone, Utc};
    let t = iso.trim();
    let utc: Option<DateTime<Utc>> = if let Ok(d) = DateTime::parse_from_rfc3339(t) {
        Some(d.with_timezone(&Utc))
    } else if let Ok(d) = NaiveDate::parse_from_str(t, "%Y-%m-%d") {
        Some(Utc.from_utc_datetime(&d.and_hms_opt(0, 0, 0).unwrap()))
    } else {
        ["%Y-%m-%dT%H:%M:%S%.f", "%Y-%m-%dT%H:%M:%S", "%Y-%m-%dT%H:%M"]
            .iter()
            .find_map(|f| NaiveDateTime::parse_from_str(t, f).ok())
            .and_then(|n| Local.from_local_datetime(&n).earliest())
            .map(|d| d.with_timezone(&Utc))
    };
    match utc {
        Some(d) => {
            let l = d.with_timezone(&Local);
            format!("{}{}", l.format("%Y").to_string().trim_start_matches('+'), l.format("%m%d"))
        }
        None => "NaNNaNNaN".into(),
    }
}

// ---- hashing ------------------------------------------------------------------------------------

pub fn sha256(data: &[u8]) -> String {
    let d = Sha256::digest(data);
    let mut s = String::with_capacity(71);
    s.push_str("sha256:");
    for b in d {
        s.push_str(&format!("{b:02x}"));
    }
    s
}

// ---- processes ------------------------------------------------------------------------------------

/// `spawnSync('git', args, { cwd, encoding: 'utf8' })`; `None` when it fails and `allow_fail`.
pub fn git(root: &str, args: &[&str], allow_fail: bool) -> Result<Option<String>> {
    let r = Command::new("git").args(args).current_dir(root).stdin(Stdio::null()).output();
    match r {
        Ok(o) if o.status.success() => Ok(Some(String::from_utf8_lossy(&o.stdout).into_owned())),
        Ok(o) => {
            if allow_fail {
                Ok(None)
            } else {
                Err(Error::Other(format!(
                    "git {} failed: {}",
                    args.join(" "),
                    js_trim(&String::from_utf8_lossy(&o.stderr))
                )))
            }
        }
        Err(_) => {
            if allow_fail {
                Ok(None)
            } else {
                Err(Error::Other(format!("git {} failed: ", args.join(" ")).trim_end().to_string()))
            }
        }
    }
}

pub fn git_out(root: &str, args: &[&str]) -> Result<String> {
    Ok(git(root, args, false)?.unwrap_or_default())
}

/// `execFileSync('git', args, { cwd })`: raw bytes; stderr goes to ours.
pub fn git_buffer(root: &str, args: &[&str]) -> Result<Vec<u8>> {
    let r = Command::new("git")
        .args(args)
        .current_dir(root)
        .stdin(Stdio::null())
        .stderr(Stdio::inherit())
        .output()
        .map_err(|e| Error::Other(format!("spawnSync git {}", io_message(&e, "spawn", "git"))))?;
    if !r.status.success() {
        return Err(Error::Other(format!("Command failed: git {}", args.join(" "))));
    }
    Ok(r.stdout)
}

pub fn find_repo_root(start: &str) -> Result<Option<String>> {
    Ok(git(start, &["rev-parse", "--show-toplevel"], true)?
        .filter(|s| !s.is_empty())
        .map(|s| js_trim(&s).to_string()))
}

// ---- globs ------------------------------------------------------------------------------------

#[derive(Clone, Copy, Debug)]
enum G {
    Lit(u16),
    /// `[^/]*`
    Seg,
    /// `[^/]`
    One,
    /// `.*` (no line terminators)
    Any,
    /// `(?:.*/)?`
    Dirs,
}

fn glob_tokens(glob: &[u16]) -> Vec<G> {
    let star = b'*' as u16;
    let slash = b'/' as u16;
    let mut out = Vec::new();
    let mut i = 0;
    while i < glob.len() {
        let c = glob[i];
        if c == star {
            if i + 1 < glob.len() && glob[i + 1] == star {
                let at_seg_start = i == 0 || glob[i - 1] == slash;
                let followed_by_slash = i + 2 < glob.len() && glob[i + 2] == slash;
                if at_seg_start && followed_by_slash {
                    out.push(G::Dirs);
                    i += 3;
                    continue;
                }
                out.push(G::Any);
                i += 2;
                continue;
            }
            out.push(G::Seg);
        } else if c == b'?' as u16 {
            out.push(G::One);
        } else {
            out.push(G::Lit(c));
        }
        i += 1;
    }
    out
}

fn is_lt_unit(u: u16) -> bool {
    matches!(u, 0x0a | 0x0d | 0x2028 | 0x2029)
}

fn glob_match_at(t: &[G], s: &[u16], ti: usize, si: usize, memo: &mut HashMap<(usize, usize), bool>) -> bool {
    let key = (ti, si);
    if let Some(v) = memo.get(&key) {
        return *v;
    }
    let slash = b'/' as u16;
    let r = if ti == t.len() {
        si == s.len()
    } else {
        match t[ti] {
            G::Lit(c) => si < s.len() && s[si] == c && glob_match_at(t, s, ti + 1, si + 1, memo),
            G::One => si < s.len() && s[si] != slash && glob_match_at(t, s, ti + 1, si + 1, memo),
            G::Seg => {
                let mut j = si;
                loop {
                    if glob_match_at(t, s, ti + 1, j, memo) {
                        break true;
                    }
                    if j < s.len() && s[j] != slash {
                        j += 1;
                    } else {
                        break false;
                    }
                }
            }
            G::Any => {
                let mut j = si;
                loop {
                    if glob_match_at(t, s, ti + 1, j, memo) {
                        break true;
                    }
                    if j < s.len() && !is_lt_unit(s[j]) {
                        j += 1;
                    } else {
                        break false;
                    }
                }
            }
            G::Dirs => {
                if glob_match_at(t, s, ti + 1, si, memo) {
                    true
                } else {
                    // `.*` then `/`
                    let mut j = si;
                    let mut found = false;
                    while j < s.len() && !is_lt_unit(s[j]) {
                        if s[j] == slash && glob_match_at(t, s, ti + 1, j + 1, memo) {
                            found = true;
                            break;
                        }
                        j += 1;
                    }
                    found
                }
            }
        }
    };
    memo.insert(key, r);
    r
}

/// `globToRegExp(glob).test(file)` of the JS tool (regex over UTF-16 code units).
pub fn glob_match(glob: &str, file: &str) -> bool {
    let g: Vec<u16> = glob.encode_utf16().collect();
    let s: Vec<u16> = file.encode_utf16().collect();
    let t = glob_tokens(&g);
    let mut memo = HashMap::new();
    glob_match_at(&t, &s, 0, 0, &mut memo)
}

pub fn matches_any(file: &str, globs: &[Value]) -> bool {
    globs.iter().any(|g| glob_match(&g.js_string(), file))
}

// ---- argv -------------------------------------------------------------------------------------

pub struct Args {
    pub positional: Vec<String>,
    pub flags: Map<Value>,
}

pub fn parse_args(argv: &[String]) -> Args {
    let mut positional = Vec::new();
    let mut flags: Map<Value> = Map::new();
    let mut i = 0;
    while i < argv.len() {
        let a = &argv[i];
        if let Some(stripped) = a.strip_prefix("--") {
            let (key, val): (String, Value) = match a.find('=').filter(|&e| e > 0) {
                Some(eq) => (a[2..eq].to_string(), Value::Str(a[eq + 1..].to_string())),
                None => {
                    let key = stripped.to_string();
                    let mut val = match argv.get(i + 1) {
                        Some(next) if !next.starts_with("--") => {
                            i += 1;
                            Value::Str(next.clone())
                        }
                        _ => Value::Bool(true),
                    };
                    // Agents often write `--paths a b`; take every following non-flag token.
                    if key == "paths" {
                        if let Value::Str(first) = &val {
                            let mut more = Vec::new();
                            while let Some(next) = argv.get(i + 1) {
                                if next.starts_with("--") {
                                    break;
                                }
                                i += 1;
                                more.push(next.clone());
                            }
                            if !more.is_empty() {
                                let mut all = vec![first.clone()];
                                all.extend(more);
                                val = Value::Str(all.join(","));
                            }
                        }
                    }
                    (key, val)
                }
            };
            match flags.get(&key) {
                None => flags.set(key, val),
                Some(prev) => {
                    let mut list = prev.concat_list();
                    list.push(val);
                    flags.set(key, Value::Arr(list));
                }
            }
        } else {
            positional.push(a.clone());
        }
        i += 1;
    }
    Args { positional, flags }
}

/// `list(v)`: comma-separated values from one or more flags.
pub fn list(v: &Value) -> Vec<String> {
    match v {
        Value::Undefined | Value::Null | Value::Bool(true) => Vec::new(),
        _ => v
            .concat_list()
            .iter()
            .flat_map(|x| x.js_string().split(',').map(|s| js_trim(s).to_string()).collect::<Vec<_>>())
            .filter(|s| !s.is_empty())
            .collect(),
    }
}

pub fn slugify(title: &str) -> String {
    let lower = title.to_lowercase();
    let ascii: String = lower.nfkd().filter(|c| c.is_ascii()).collect();
    let mut s = String::new();
    let mut in_sep = false;
    for c in ascii.chars() {
        if c.is_ascii_lowercase() || c.is_ascii_digit() {
            s.push(c);
            in_sep = false;
        } else if !in_sep {
            s.push('-');
            in_sep = true;
        }
    }
    let t = s.trim_matches('-');
    t.chars().take(48).collect()
}

/// `String.prototype.replace` replacement-pattern expansion for a match without groups.
pub fn expand_replacement(rep: &str, matched: &str, before: &str, after: &str) -> String {
    let mut out = String::new();
    let b = rep.as_bytes();
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'$' && i + 1 < b.len() {
            match b[i + 1] {
                b'$' => {
                    out.push('$');
                    i += 2;
                    continue;
                }
                b'&' => {
                    out.push_str(matched);
                    i += 2;
                    continue;
                }
                b'`' => {
                    out.push_str(before);
                    i += 2;
                    continue;
                }
                b'\'' => {
                    out.push_str(after);
                    i += 2;
                    continue;
                }
                _ => {}
            }
        }
        let ch = rep[i..].chars().next().unwrap();
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

// ---- String.prototype.localeCompare ------------------------------------------------------------

/// ICU root collation order (alternate=non-ignorable) for ASCII, as Node's localeCompare
/// sorts: whitespace, punctuation and symbols, digits, then letters (lower before upper).
const ASCII_PRIMARY_ORDER: &[u8] = b"\t\n\x0b\x0c\r _-,;:!?.'\"()[]{}@*/\\&#%`^+<=>|~$0123456789";

fn ascii_weights(c: u8) -> Option<(u32, u32)> {
    if let Some(pos) = ASCII_PRIMARY_ORDER.iter().position(|&x| x == c) {
        return Some((pos as u32 + 1, 0));
    }
    if c.is_ascii_alphabetic() {
        let base = ASCII_PRIMARY_ORDER.len() as u32 + 1 + (c.to_ascii_lowercase() - b'a') as u32;
        return Some((base, if c.is_ascii_uppercase() { 1 } else { 0 }));
    }
    None // control characters are ignorable
}

fn collation_keys(s: &str) -> (Vec<u32>, Vec<u32>, Vec<u32>) {
    let (mut p, mut sec, mut t) = (Vec::new(), Vec::new(), Vec::new());
    for c in s.chars() {
        if c.is_ascii() {
            if let Some((w, case)) = ascii_weights(c as u8) {
                p.push(w);
                sec.push(0);
                t.push(case);
            }
            continue;
        }
        let mut base_seen = false;
        for d in std::iter::once(c).nfd() {
            if d.is_ascii() {
                if let Some((w, case)) = ascii_weights(d as u8) {
                    p.push(w);
                    sec.push(0);
                    t.push(case);
                    base_seen = true;
                }
            } else if base_seen && unicode_normalization::char::is_combining_mark(d) {
                sec.push(1 + d as u32);
            } else {
                p.push(0x1000 + d as u32);
                sec.push(0);
                t.push(if d.is_uppercase() { 1 } else { 0 });
                base_seen = true;
            }
        }
    }
    (p, sec, t)
}

/// `a.localeCompare(b)` (exact for ASCII; non-ASCII approximated). Ties fall back to the
/// byte order, which is the order the stable JS sort kept from readdir.
pub fn locale_compare(a: &str, b: &str) -> Ordering {
    let (ka, kb) = (collation_keys(a), collation_keys(b));
    ka.0.cmp(&kb.0).then(ka.1.cmp(&kb.1)).then(ka.2.cmp(&kb.2)).then(a.as_bytes().cmp(b.as_bytes()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn locale_compare_matches_node_for_ascii() {
        // Node.js 25 (ICU, en-US): [...names].sort((a, b) => a.localeCompare(b))
        let expected = [
            "_x", "-x", ".x", "~x", "1", "10", "2", "a", "A", "a b", "a_b", "a-b", "a,", "a;", "a!", "a.b", "a'", "a(",
            "a)", "a[", "a]", "a{", "a}", "a@", "a&", "a#", "a%", "a`", "a^", "a+", "a=", "a$", "a1", "ab", "aB", "Ab",
            "AB", "b", "B", "nexum-pack.yaml", "README.md", "rules", "x_y.md", "x-y.md", "x.md", "X.md", "xy.md", "Z",
        ];
        let mut v: Vec<&str> = expected.to_vec();
        v.reverse();
        v.sort_by(|a, b| locale_compare(a, b));
        assert_eq!(v, expected);
    }

    #[test]
    fn paths() {
        assert_eq!(join(&["/a/b", "../c", "d/"]), "/a/c/d/");
        assert_eq!(relative("/a/b/c", "/a/d"), "../../d");
        assert_eq!(relative("/a", "/a/b/c.md"), "b/c.md");
        assert_eq!(resolve(&["/a/b/", "./c/"]), "/a/b/c");
        assert_eq!(basename("/a/b/"), "b");
    }

    #[test]
    fn slug() {
        assert_eq!(slugify("Filter todos by DONE!"), "filter-todos-by-done");
        assert_eq!(slugify("支付 Café"), "cafe");
    }
}

#[cfg(test)]
mod glob_vectors {
    /// tests/vectors/glob.json: generated from the 0.1.0 JS glob semantics.
    #[test]
    fn glob_vectors() {
        let v = crate::value::parse_json(include_str!("../../tests/vectors/glob.json")).unwrap();
        for c in v.get("cases").as_arr().unwrap() {
            let (g, p) = (c.get("glob").js_string(), c.get("path").js_string());
            assert_eq!(super::glob_match(&g, &p), c.get("match").truthy(), "{g} ~ {p}");
        }
    }
}
