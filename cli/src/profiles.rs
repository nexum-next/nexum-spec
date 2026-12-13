//! User defaults supply only a missing engineering source. Never copy them to a project.
use std::path::Path;

use crate::error::{Error, Result};
use crate::proto::allow_keys;
use crate::util::{exists, git, glob_match, join, read_text};
use crate::value::Value;
use crate::yaml::parse_yaml;

fn config_path() -> Option<String> {
    let absolute = |key| std::env::var(key).ok().filter(|s| Path::new(s).is_absolute());
    let base = absolute("XDG_CONFIG_HOME").or_else(|| {
        let home = absolute("HOME").or_else(|| absolute("USERPROFILE"))?;
        Some(join(&[&home, ".config"]))
    })?;
    Some(join(&[&base, "nexum-spec", "config.yaml"]))
}

// Parse only network remotes. The general cache key also accepts local paths and
// folds path case, which could associate an unrelated checkout with a team.
fn network_parts(url: &str) -> Option<(&str, &str)> {
    let (authority, path) = match url.split_once("://") {
        Some(("https" | "http" | "ssh" | "git", rest)) => rest.split_once('/')?,
        Some(_) => return None,
        None => url.split_once(':')?,
    };
    let host = authority.rsplit('@').next()?;
    let path = path.trim_end_matches('/');
    let path = path.strip_suffix(".git").unwrap_or(path);
    if !valid_host(host) || authority.contains('/') || authority.contains(char::is_whitespace) || !valid_path(path) {
        return None;
    }
    Some((host, path))
}

fn valid_host(host: &str) -> bool {
    let (name, port) = host.split_once(':').map_or((host, None), |(h, p)| (h, Some(p)));
    !name.is_empty()
        && name.bytes().all(|b| b.is_ascii_alphanumeric() || b".-".contains(&b))
        && port.map_or(true, |p| p.parse::<u16>().is_ok())
}

fn valid_path(path: &str) -> bool {
    !path.contains(['\\', '?', '#', '%', '@', ':'])
        && !path.chars().any(char::is_whitespace)
        && !path.split('/').any(|part| matches!(part, "" | "." | ".."))
}

// The selected URL becomes part of a task's Git-tracked input. Do not accept
// credentials or resolve relative asset paths inside the business checkout.
fn valid_source(repo: &str) -> bool {
    if Path::new(repo.strip_prefix("file://").unwrap_or(repo)).is_absolute() {
        return true;
    }
    if repo.starts_with('-') || network_parts(repo).is_none() {
        return false;
    }
    match repo.split_once('@') {
        None => true,
        Some((user, _)) => !user.strip_prefix("ssh://").unwrap_or(user).contains(':'),
    }
}

fn matches(pattern: &str, origin: Option<(&str, &str)>) -> Option<bool> {
    let (host, path) = pattern.split_once('/')?;
    let (org, _) = path.split_once('/')?;
    if !valid_host(host) || !valid_path(path) || org.contains('*') {
        return None;
    }
    Some(origin.is_some_and(|(h, p)| host.eq_ignore_ascii_case(h) && glob_match(path, p)))
}

fn select(config: &Value, remote: &str) -> Result<Option<Value>> {
    allow_keys(config, "config", &["version", "profiles"])?;
    if !matches!(config.get("version"), Value::Num(n) if *n == 1.0) {
        return Err(Error::Usage("version must be 1".into()));
    }
    let profiles = config
        .get("profiles")
        .as_arr()
        .ok_or_else(|| Error::Usage("profiles must be a list".into()))?;
    let origin = network_parts(remote);
    let mut selected = None;
    for (i, item) in profiles.iter().enumerate() {
        let key = format!("profiles[{i}]");
        allow_keys(item, &key, &["name", "match", "engineering"])?;
        if !item.get("name").is_undefined() && !item.get("name").as_str().is_some_and(|s| !s.trim().is_empty()) {
            return Err(Error::Usage(format!("{key}.name must be a non-empty string")));
        }
        let scope = item.get("match");
        allow_keys(scope, &format!("{key}.match"), &["repositories"])?;
        let patterns = scope
            .get("repositories")
            .as_arr()
            .filter(|a| !a.is_empty())
            .ok_or_else(|| Error::Usage(format!("{key}.match.repositories must be a non-empty list")))?;
        let mut matched = false;
        for pattern in patterns {
            matched |= pattern
                .as_str()
                .and_then(|p| matches(p, origin))
                .ok_or_else(|| Error::Usage(format!("{key}: expected a scope like git.example.com/org/**")))?;
        }
        let eng = item.get("engineering");
        allow_keys(eng, &format!("{key}.engineering"), &["repository", "ref"])?;
        let repo = eng.get("repository").as_str().unwrap_or("");
        if !valid_source(repo) {
            return Err(Error::Usage(format!(
                "{key}: use a Git URL without embedded credentials or an absolute path"
            )));
        }
        if !eng.get("ref").is_undefined() && !eng.get("ref").as_str().is_some_and(|s| !s.trim().is_empty()) {
            return Err(Error::Usage(format!("{key}.engineering.ref must be a non-empty string")));
        }
        if matched && selected.replace(eng.clone()).is_some() {
            return Err(Error::Usage(
                "multiple profiles match origin; narrow match.repositories to one profile".into(),
            ));
        }
    }
    Ok(selected)
}

pub fn for_repo(home: &str) -> Result<Option<Value>> {
    let Some(path) = config_path().filter(|p| exists(p)) else {
        return Ok(None);
    };
    let data = parse_yaml(&read_text(&path)?).map_err(|e| Error::Usage(format!("{path}: {}", e.0)))?;
    let origin = git(home, &["remote", "get-url", "origin"], true)?.unwrap_or_default();
    select(&data, origin.trim()).map_err(|e| Error::Usage(format!("{path}: {}", e.message())))
}
