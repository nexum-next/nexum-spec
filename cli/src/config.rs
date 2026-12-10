//! Loads the layered configuration: plugin core -> team packs (in order) -> project.
//! Profiles are defaults (any layer may tune them); policy floors only ever raise.

use crate::error::{usage, Error, Result};
use crate::util::{exists, glob_match, join, matches_any, read_dir, read_dir_names, read_text, sha256};
use crate::value::{js_ge, js_gt, strict_eq, Map, Obj, Value};
use crate::yaml::parse_yaml;

pub const NEXUM_DIR: &str = ".nexum";

pub fn load_yaml_file(p: &str) -> Result<Value> {
    let text = read_text(p).map_err(|e| Error::Usage(format!("{p}: {}", e.message())))?;
    parse_yaml(&text).map_err(|e| Error::Usage(format!("{p}: {}", e.0)))
}

/// knob name -> allowed values, least to most rigorous.
pub type Knobs = Map<Value>;

pub fn load_knobs() -> Result<Knobs> {
    let root = crate::util::plugin_root()?;
    let doc = load_yaml_file(&join(&[&root, "profiles", "knobs.yaml"]))?;
    let knobs_def = doc.p("knobs")?;
    if knobs_def.is_nullish() {
        return Err(Error::Type("Cannot convert undefined or null to object".into()));
    }
    let mut knobs = Map::new();
    for (name, def) in knobs_def.entries() {
        knobs.set(name, def.p("values")?.clone());
    }
    Ok(knobs)
}

fn knob_values<'a>(knobs: &'a Knobs, name: &str) -> Option<&'a Value> {
    knobs.get(name).filter(|v| v.truthy())
}

pub fn rank(knobs: &Knobs, name: &str, value: &Value) -> Result<usize> {
    let values = match knob_values(knobs, name) {
        Some(v) => v,
        None => return usage(format!("unknown knob: {name}")),
    };
    let list = values.as_arr().cloned().unwrap_or_default();
    match list.iter().position(|x| strict_eq(x, value)) {
        Some(i) => Ok(i),
        None => usage(format!(
            "invalid value for knob {name}: {} (expected one of {})",
            value.js_string(),
            list.iter().map(|v| if v.is_nullish() { String::new() } else { v.js_string() }).collect::<Vec<_>>().join(", ")
        )),
    }
}

pub fn max_knobs(knobs: &Knobs, a: &Value, b: &Value) -> Result<Value> {
    let mut out = a.spread();
    for (k, v) in b.entries() {
        let cur = out.get(&k).cloned().unwrap_or(Value::Undefined);
        if cur.is_undefined() || rank(knobs, &k, &v)? > rank(knobs, &k, &cur)? {
            out.set(k, v);
        }
    }
    Ok(Value::Obj(out))
}

pub struct Below {
    pub knob: String,
    pub actual: Value,
    pub required: Value,
}

impl Below {
    pub fn to_value(&self) -> Value {
        Value::Obj(Obj::new().with("knob", self.knob.as_str()).with("actual", self.actual.clone()).with("required", self.required.clone()))
    }
}

/// Knobs where `actual` is below `floor`.
pub fn compare_knobs(knobs: &Knobs, actual: &Value, floor: &Value) -> Result<Vec<Below>> {
    let mut below = Vec::new();
    for (k, v) in floor.entries() {
        let a = actual.p(&k)?.clone();
        if a.is_undefined() || rank(knobs, &k, &a)? < rank(knobs, &k, &v)? {
            below.push(Below { knob: k, actual: a, required: v });
        }
    }
    Ok(below)
}

fn validate_knob_set(knobs: &Knobs, set: &Value) -> Result<Value> {
    for (k, v) in set.entries() {
        rank(knobs, &k, &v)?;
    }
    Ok(set.or(Value::Obj(Obj::new())))
}

#[derive(Clone)]
pub struct Profile {
    pub id: Value,
    pub level: Value,
    pub description: Value,
    pub knobs: Value,
    pub source: String,
}

pub type Profiles = Map<Profile>;

pub fn load_core_profiles(knobs: &Knobs) -> Result<Profiles> {
    let root = crate::util::plugin_root()?;
    let dir = join(&[&root, "profiles"]);
    let mut profiles = Map::new();
    for f in read_dir_names(&dir)? {
        if !f.ends_with(".yaml") || f == "knobs.yaml" {
            continue;
        }
        let p = load_yaml_file(&join(&[&dir, &f]))?;
        let id = p.p("id")?.clone();
        profiles.set(
            id.key(),
            Profile {
                id,
                level: p.get("level").clone(),
                description: p.get("description").clone(),
                knobs: validate_knob_set(knobs, p.get("knobs"))?,
                source: "core".into(),
            },
        );
    }
    Ok(profiles)
}

#[derive(Clone)]
pub struct Policy {
    pub id: Value,
    pub source: String,
    pub paths: Option<Vec<Value>>,
    pub minimum_profile: Value,
    pub require: Value,
    pub reason: Value,
    pub matched_paths: Vec<String>,
}

impl Policy {
    /// `{ id, source, minimum_profile, require, reason, matched_paths }`
    pub fn summary(&self) -> Value {
        Value::Obj(
            Obj::new()
                .with("id", self.id.clone())
                .with("source", self.source.as_str())
                .with("minimum_profile", self.minimum_profile.clone())
                .with("require", self.require.clone())
                .with("reason", self.reason.clone())
                .with("matched_paths", Value::from(self.matched_paths.clone())),
        )
    }
}

fn normalize_policy(entry: &Value, source: &str) -> Result<Policy> {
    if !entry.truthy() || !entry.get("id").truthy() {
        return usage(format!("policy entry without id in {source}"));
    }
    let when = entry.get("when");
    let paths = if when.truthy() && when.get("paths").truthy() { Some(when.get("paths").concat_list()) } else { None };
    Ok(Policy {
        id: entry.get("id").clone(),
        source: source.to_string(),
        paths,
        minimum_profile: entry.get("minimum_profile").or(Value::Null),
        require: entry.get("require").or(Value::Obj(Obj::new())),
        reason: entry.get("reason").or(Value::Null),
        matched_paths: Vec::new(),
    })
}

pub fn load_project(root: &str) -> Result<Option<Value>> {
    let file = join(&[root, NEXUM_DIR, "project.yaml"]);
    if !exists(&file) {
        return Ok(None);
    }
    let doc = load_yaml_file(&file)?.or(Value::Obj(Obj::new()));
    if !doc.get("schema").is_str("nexum.project/v1") {
        return usage(format!("{file}: schema must be nexum.project/v1"));
    }
    Ok(Some(doc))
}

pub fn pack_dir(root: &str, id: &Value) -> String {
    join(&[root, NEXUM_DIR, "packs", &id.js_string()])
}

pub fn load_packs_lock(root: &str) -> Result<Value> {
    let f = join(&[root, NEXUM_DIR, "packs.lock.json"]);
    if exists(&f) {
        crate::util::read_json(&f)
    } else {
        Ok(Value::Obj(Obj::new().with("schema", "nexum.packs-lock/v1").with("packs", Value::Obj(Obj::new()))))
    }
}

#[derive(Clone)]
pub struct Pack {
    /// The manifest (`{ ...m }`), or `{ id }` when the pack is not checked out.
    pub m: Value,
    pub dir: String,
    pub missing: bool,
}

impl Pack {
    pub fn id(&self) -> Value {
        self.m.get("id").clone()
    }
}

pub fn load_pack(root: &str, r: &Value) -> Result<Pack> {
    let id = r.p("id")?;
    let dir = pack_dir(root, id);
    let manifest_path = join(&[&dir, "nexum-pack.yaml"]);
    if !exists(&manifest_path) {
        return Ok(Pack { m: Value::Obj(Obj::new().with("id", id.clone())), dir, missing: true });
    }
    let m = load_yaml_file(&manifest_path)?.or(Value::Obj(Obj::new()));
    if !m.get("schema").is_str("nexum.pack/v1") {
        return usage(format!("{manifest_path}: schema must be nexum.pack/v1"));
    }
    if !strict_eq(m.get("id"), id) {
        return usage(format!(
            "{manifest_path}: id \"{}\" does not match project reference \"{}\"",
            m.get("id").js_string(),
            id.js_string()
        ));
    }
    Ok(Pack { m: Value::Obj(m.spread()), dir, missing: false })
}

pub struct PackEntry {
    pub r#ref: Value,
    pub pack: Pack,
}

pub struct Ctx {
    pub root: String,
    pub knobs: Knobs,
    pub profiles: Profiles,
    pub project: Option<Value>,
    pub packs: Vec<PackEntry>,
    pub policies: Vec<Policy>,
    pub commands: Vec<Value>,
    pub notes: Vec<String>,
    pub default_profile: Value,
}

fn apply_profile_overrides(knobs: &Knobs, profiles: &mut Profiles, overrides: &Value, source: &str) -> Result<()> {
    for (pid, set) in overrides.entries() {
        let cur = match profiles.get(&pid) {
            Some(p) => p.clone(),
            None => return usage(format!("{source}: overrides unknown profile \"{pid}\"")),
        };
        validate_knob_set(knobs, &set)?;
        let mut merged = cur.knobs.spread();
        for (k, v) in set.entries() {
            merged.set(k, v);
        }
        profiles.set(pid, Profile { knobs: Value::Obj(merged), source: source.to_string(), ..cur });
    }
    Ok(())
}

fn with_source(c: &Value, source: &str) -> Value {
    let mut o = c.spread();
    o.set("source", Value::from(source));
    Value::Obj(o)
}

fn source_of(c: &Value) -> String {
    c.get("source").js_string()
}

/// Resolve everything a task needs from the layered config.
pub fn load_context(root: &str) -> Result<Ctx> {
    let knobs = load_knobs()?;
    let mut profiles = load_core_profiles(&knobs)?;
    let project = load_project(root)?;
    let mut packs = Vec::new();
    let mut policies = Vec::new();
    let mut commands: Vec<Value> = Vec::new();
    let mut notes = Vec::new();
    let lock = load_packs_lock(root)?;
    let _ = &lock;

    if let Some(project) = &project {
        for r in project.get("packs").or(Value::Arr(vec![])).iter_items("project.packs")? {
            let pack = load_pack(root, &r)?;
            let missing = pack.missing;
            let pid = pack.id().js_string();
            packs.push(PackEntry { r#ref: r.clone(), pack: pack.clone() });
            if missing {
                continue;
            }
            let src = format!("pack:{pid}");
            apply_profile_overrides(&knobs, &mut profiles, pack.m.get("profiles"), &src)?;
            for p in pack.m.get("policy").or(Value::Arr(vec![])).iter_items("pack.policy")? {
                policies.push(normalize_policy(&p, &src)?);
            }
            for c in pack.m.get("commands").or(Value::Arr(vec![])).iter_items("pack.commands")? {
                commands.push(with_source(&c, &src));
            }
        }
        apply_profile_overrides(&knobs, &mut profiles, project.get("profiles"), "project")?;
        for p in project.get("policy").or(Value::Arr(vec![])).iter_items("project.policy")? {
            policies.push(normalize_policy(&p, "project")?);
        }
        for c in project.get("commands").or(Value::Arr(vec![])).iter_items("project.commands")? {
            // A project may redefine how a pack command runs in this repository (e.g. `test`),
            // but a command the pack requires stays required.
            let from_packs: Vec<usize> = commands
                .iter()
                .enumerate()
                .filter(|(_, x)| strict_eq(x.get("id"), c.get("id")) && source_of(x).starts_with("pack:"))
                .map(|(i, _)| i)
                .collect();
            if from_packs.is_empty() {
                commands.push(with_source(&c, "project"));
                continue;
            }
            let pack_required = from_packs.iter().any(|&i| !matches!(commands[i].get("required"), Value::Bool(false)));
            let sources: Vec<String> = from_packs.iter().map(|&i| source_of(&commands[i])).collect();
            let mut o = c.spread();
            o.set("required", Value::Bool(pack_required || !matches!(c.get("required"), Value::Bool(false))));
            o.set("source", Value::from("project"));
            o.set("overrides", Value::from(sources.clone()));
            let first = from_packs[0];
            commands[first] = Value::Obj(o);
            for &i in from_packs[1..].iter().rev() {
                commands.remove(i);
            }
            notes.push(format!(
                "command {} from {} is overridden by the project{}",
                c.get("id").js_string(),
                sources.join(", "),
                if pack_required && matches!(c.get("required"), Value::Bool(false)) {
                    " (kept required: a pack requires it)"
                } else {
                    ""
                }
            ));
        }
    }
    for p in &policies {
        if p.minimum_profile.truthy() && !profiles.contains(&p.minimum_profile.key()) {
            return usage(format!(
                "policy {} ({}) references unknown profile {}",
                p.id.js_string(),
                p.source,
                p.minimum_profile.js_string()
            ));
        }
        validate_knob_set(&knobs, &p.require)?;
    }
    let mut ids: Vec<Value> = Vec::new();
    for c in &commands {
        if !c.get("id").truthy() || !c.get("run").truthy() {
            return usage(format!("command entries need id and run ({})", source_of(c)));
        }
        if ids.iter().any(|x| strict_eq(x, c.get("id"))) {
            let id = c.get("id").js_string();
            return usage(format!(
                "duplicate command id \"{id}\" ({}); rename one, or define \"{id}\" in .nexum/project.yaml to override the pack commands",
                source_of(c)
            ));
        }
        ids.push(c.get("id").clone());
    }
    let default_profile = project.as_ref().map(|p| p.get("default_profile").clone()).unwrap_or(Value::Undefined).or(Value::from("lite"));
    Ok(Ctx { root: root.to_string(), knobs, profiles, project, packs, policies, commands, notes, default_profile })
}

pub fn match_policies(ctx: &Ctx, files: &[String]) -> Vec<Policy> {
    let mut matched = Vec::new();
    for p in &ctx.policies {
        match &p.paths {
            None => matched.push(Policy { matched_paths: vec![], ..p.clone() }),
            Some(globs) => {
                let hits: Vec<String> = files.iter().filter(|f| matches_any(f, globs)).cloned().collect();
                if !hits.is_empty() {
                    matched.push(Policy { matched_paths: hits, ..p.clone() });
                }
            }
        }
    }
    matched
}

pub fn profile_level<'a>(ctx: &'a Ctx, id: &Value) -> Result<&'a Value> {
    match ctx.profiles.get(&id.key()) {
        Some(p) => Ok(&p.level),
        None => Err(Error::Type("Cannot read properties of undefined (reading 'level')".into())),
    }
}

pub struct Floor {
    pub floor: Value,
    pub minimum_profile: Value,
}

pub fn floor_for(ctx: &Ctx, matched: &[Policy]) -> Result<Floor> {
    let mut floor = Value::Obj(Obj::new());
    let mut minimum = Value::Null;
    for p in matched {
        if p.minimum_profile.truthy() {
            let prof = ctx
                .profiles
                .get(&p.minimum_profile.key())
                .ok_or_else(|| Error::Type("Cannot read properties of undefined (reading 'knobs')".into()))?;
            floor = max_knobs(&ctx.knobs, &floor, &prof.knobs)?;
            if !minimum.truthy() || js_gt(profile_level(ctx, &p.minimum_profile)?, profile_level(ctx, &minimum)?) {
                minimum = p.minimum_profile.clone();
            }
        }
        floor = max_knobs(&ctx.knobs, &floor, &p.require)?;
    }
    Ok(Floor { floor, minimum_profile: minimum })
}

pub struct Effective {
    pub effective: Value,
    pub clamped: Vec<Below>,
}

/// Effective knobs = max(profile knobs + task overrides, policy floor).
pub fn effective_knobs(ctx: &Ctx, profile_id: &Value, overrides: &Value, floor: &Value) -> Result<Effective> {
    let profile = match ctx.profiles.get(&profile_id.key()) {
        Some(p) => p,
        None => return usage(format!("unknown profile: {} (available: {})", profile_id.js_string(), profile_names(ctx))),
    };
    for (k, v) in overrides.entries() {
        rank(&ctx.knobs, &k, &v)?;
    }
    let mut requested = profile.knobs.spread();
    for (k, v) in overrides.entries() {
        requested.set(k, v);
    }
    let requested = Value::Obj(requested);
    let effective = max_knobs(&ctx.knobs, &requested, floor)?;
    let clamped = compare_knobs(&ctx.knobs, &requested, floor)?;
    Ok(Effective { effective, clamped })
}

pub fn profile_names(ctx: &Ctx) -> String {
    ctx.profiles.keys().cloned().collect::<Vec<_>>().join(", ")
}

pub fn profile_level_ok(ctx: &Ctx, profile_id: &Value, minimum: &Value) -> Result<bool> {
    if !minimum.truthy() {
        return Ok(true);
    }
    Ok(js_ge(profile_level(ctx, profile_id)?, profile_level(ctx, minimum)?))
}

// ---- standards & rules ------------------------------------------------------------------------

pub struct Source {
    pub name: Value,
    pub dir: String,
}

pub fn standard_sources(ctx: &Ctx) -> Vec<Source> {
    let mut sources = Vec::new();
    for e in &ctx.packs {
        if !e.pack.missing {
            sources.push(Source { name: e.pack.id(), dir: e.pack.dir.clone() });
        }
    }
    sources.push(Source { name: Value::from("project"), dir: join(&[&ctx.root, NEXUM_DIR]) });
    sources
}

#[derive(Clone)]
pub struct Standard {
    pub id: String,
    pub source: Value,
    pub description: Value,
    pub applies_to: Vec<Value>,
    pub path: String,
    pub exists: bool,
    pub digest: Option<String>,
}

pub fn load_standards(ctx: &Ctx) -> Result<Vec<Standard>> {
    let mut out = Vec::new();
    for src in standard_sources(ctx) {
        let index_path = join(&[&src.dir, "standards", "index.yml"]);
        if !exists(&index_path) {
            continue;
        }
        let index = load_yaml_file(&index_path)?.or(Value::Obj(Obj::new()));
        for (folder, files) in index.entries() {
            for (file, meta) in files.or(Value::Obj(Obj::new())).entries() {
                let rel = format!("{folder}/{file}");
                let p = join(&[&src.dir, "standards", &folder, &format!("{file}.md")]);
                let ex = exists(&p);
                let description = if meta.truthy() { meta.get("description").or(Value::from("")) } else { Value::from("") };
                let applies_to = if meta.truthy() && meta.get("applies_to").truthy() {
                    meta.get("applies_to").concat_list()
                } else {
                    Vec::new()
                };
                let digest = if ex { Some(sha256(read_text(&p)?.as_bytes())) } else { None };
                out.push(Standard {
                    id: format!("{}:{rel}", src.name.js_string()),
                    source: src.name.clone(),
                    description,
                    applies_to,
                    path: p,
                    exists: ex,
                    digest,
                });
            }
        }
    }
    Ok(out)
}

pub struct Unindexed {
    pub source: Value,
    pub path: String,
}

pub fn unindexed_standards(ctx: &Ctx) -> Result<Vec<Unindexed>> {
    let mut report = Vec::new();
    for src in standard_sources(ctx) {
        let base = join(&[&src.dir, "standards"]);
        if !exists(&base) {
            continue;
        }
        let indexed: Vec<String> =
            load_standards(ctx)?.into_iter().filter(|s| strict_eq(&s.source, &src.name)).map(|s| s.path).collect();
        fn walk(d: &str, src: &Source, indexed: &[String], report: &mut Vec<Unindexed>) -> Result<()> {
            for e in read_dir(d).map_err(|e| crate::util::io_err(e, "scandir", d))? {
                let p = join(&[d, &e.name]);
                if e.is_dir {
                    walk(&p, src, indexed, report)?;
                } else if e.name.ends_with(".md") && e.name.to_lowercase() != "readme.md" && !indexed.contains(&p) {
                    report.push(Unindexed { source: src.name.clone(), path: p });
                }
            }
            Ok(())
        }
        walk(&base, &src, &indexed, &mut report)?;
    }
    Ok(report)
}

pub struct Rule {
    pub path: String,
}

pub fn load_rules(ctx: &Ctx) -> Result<Vec<Rule>> {
    let mut rules = Vec::new();
    for src in standard_sources(ctx) {
        let dir = join(&[&src.dir, "rules"]);
        if !exists(&dir) {
            continue;
        }
        let mut names = read_dir_names(&dir)?;
        names.sort_by(|a, b| crate::value::cmp_utf16(a, b));
        for f in names {
            if !f.ends_with(".md") || f.to_lowercase() == "readme.md" {
                continue;
            }
            rules.push(Rule { path: join(&[&dir, &f]) });
        }
    }
    Ok(rules)
}

pub fn standard_matches(s: &Standard, files: &[String]) -> bool {
    !s.applies_to.is_empty() && files.iter().any(|f| s.applies_to.iter().any(|g| glob_match(&g.js_string(), f)))
}
