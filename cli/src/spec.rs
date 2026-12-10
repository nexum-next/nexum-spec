//! Parses spec.md: sections are identified by the English key in parentheses, e.g.
//! "## 验收标准 (Acceptance Criteria)" or "## Acceptance Criteria". The digests here are the
//! approval binding shared with Nexum Coding Harness (see tests/vectors/digests.json).

use std::sync::OnceLock;

use regex::Regex;

use crate::util::{is_lt, is_ws, js_trim, js_trim_end, sha256, DOT, WS};
use crate::value::Map;

pub const CONTRACT_SECTIONS: [&str; 6] =
    ["goal", "scope", "non-goals", "acceptance criteria", "design & decisions", "risks & rollback"];

pub fn required_sections(depth: &str) -> Option<&'static [&'static str]> {
    match depth {
        "brief" => Some(&["goal", "scope", "acceptance criteria", "verification"]),
        "full" => Some(&[
            "goal",
            "scope",
            "non-goals",
            "current state",
            "acceptance criteria",
            "design & decisions",
            "risks & rollback",
            "verification",
        ]),
        _ => None,
    }
}

/// `heading.match(/\(([^)]+)\)\s*$/)` → key, else the heading; trimmed and lower-cased.
pub fn section_key(heading: &str) -> String {
    let t = js_trim_end(heading);
    let mut key: Option<&str> = None;
    if let Some(inner) = t.strip_suffix(')') {
        // `(` must come after the last `)` of `inner`, with at least one char before the final `)`.
        let after_close = inner.rfind(')').map(|i| i + 1).unwrap_or(0);
        if let Some(open_rel) = inner[after_close..].find('(') {
            let open = after_close + open_rel;
            let content = &inner[open + 1..];
            if !content.is_empty() {
                key = Some(content);
            }
        }
    }
    js_trim(key.unwrap_or(heading)).to_lowercase()
}

/// `line.match(/^##\s+(.+?)\s*$/)` with ECMAScript semantics.
fn match_h2(line: &str) -> Option<String> {
    let rest: Vec<char> = line.strip_prefix("##")?.chars().collect();
    let n = rest.len();
    let lead = rest.iter().take_while(|&&c| is_ws(c)).count();
    if lead == 0 {
        return None;
    }
    // suffix_ws[i]: rest[i..] is all whitespace
    let mut suffix_ws = vec![true; n + 1];
    for i in (0..n).rev() {
        suffix_ws[i] = suffix_ws[i + 1] && is_ws(rest[i]);
    }
    for k in (1..=lead).rev() {
        for e in k + 1..=n {
            if is_lt(rest[e - 1]) {
                break;
            }
            if suffix_ws[e] {
                return Some(rest[k..e].iter().collect());
            }
        }
    }
    None
}

/// Sections by key; a repeated key keeps the content of its last occurrence.
pub fn parse_sections(md: &str) -> Map<String> {
    let normalized = md.replace("\r\n", "\n").replace('\r', "\n");
    let mut sections: Map<Vec<String>> = Map::new();
    let mut order: Vec<String> = Vec::new();
    let mut current: Option<String> = None;
    let mut in_fence = false;
    for line in normalized.split('\n') {
        if line.starts_with("```") {
            in_fence = !in_fence;
        }
        if !in_fence {
            if let Some(h) = match_h2(line) {
                let k = section_key(&h);
                sections.set(k.clone(), Vec::new());
                order.push(k.clone());
                current = Some(k);
                continue;
            }
        }
        if let Some(c) = &current {
            sections.get_mut(c).unwrap().push(line.to_string());
        }
    }
    let mut out = Map::new();
    for k in order {
        let body = sections.get(&k).unwrap().join("\n");
        out.set(k, js_trim(&body).to_string());
    }
    out
}

/// Remove `<!-- … -->` comments, trailing whitespace per line, and blank lines.
fn normalize(text: &str) -> String {
    let mut s = String::with_capacity(text.len());
    let mut rest = text;
    loop {
        match rest.find("<!--") {
            Some(start) => match rest[start + 4..].find("-->") {
                Some(end_rel) => {
                    s.push_str(&rest[..start]);
                    rest = &rest[start + 4 + end_rel + 3..];
                }
                None => {
                    s.push_str(rest);
                    break;
                }
            },
            None => {
                s.push_str(rest);
                break;
            }
        }
    }
    s.split('\n').map(js_trim_end).filter(|l| !js_trim(l).is_empty()).collect::<Vec<_>>().join("\n")
}

/// Digest over the contract-bearing sections only: editing notes, plan progress or open
/// questions does not invalidate an approval; changing scope/AC/design does.
pub fn contract_digest(md: &str) -> String {
    let s = parse_sections(md);
    let parts: Vec<String> = CONTRACT_SECTIONS
        .iter()
        .map(|k| format!("## {k}\n{}", normalize(s.get(k).map(String::as_str).unwrap_or(""))))
        .collect();
    sha256(parts.join("\n\n").as_bytes())
}

/// `md.replace(/^(\s*[-*]\s*)\[[ xX]\]/gm, '$1[ ]')`
fn uncheck_boxes(md: &str) -> String {
    let c: Vec<char> = md.chars().collect();
    let mut out = c.clone();
    for p in 0..c.len() {
        if c[p] != '[' || p + 2 >= c.len() || !matches!(c[p + 1], ' ' | 'x' | 'X') || c[p + 2] != ']' {
            continue;
        }
        // whitespace, then the bullet
        let mut q = p;
        while q > 0 && is_ws(c[q - 1]) {
            q -= 1;
        }
        if q == 0 || !matches!(c[q - 1], '-' | '*') {
            continue;
        }
        let dash = q - 1;
        // whitespace back to a line start
        let mut r = dash;
        let mut line_start = false;
        while r > 0 && is_ws(c[r - 1]) {
            if is_lt(c[r - 1]) {
                line_start = true;
            }
            r -= 1;
        }
        if r == 0 || line_start {
            out[p + 1] = ' ';
        }
    }
    out.into_iter().collect()
}

pub fn plan_digest(md: &str) -> String {
    sha256(normalize(&uncheck_boxes(md)).as_bytes())
}

#[derive(Clone, Debug)]
pub struct Ac {
    pub id: String,
    pub text: String,
    pub duplicate: bool,
}

fn ac_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(&format!(r"^{WS}*[-*]{WS}*\**(AC-[0-9]+)\**{WS}*[:：.、\-]?{WS}*({DOT}*)$")).unwrap()
    })
}

pub fn parse_acceptance_criteria(md: &str) -> Vec<Ac> {
    let s = parse_sections(md);
    let body = s.get("acceptance criteria").cloned().unwrap_or_default();
    let mut acs = Vec::new();
    let mut seen: Vec<String> = Vec::new();
    for line in body.split('\n') {
        if let Some(m) = ac_re().captures(line) {
            let id = m[1].to_string();
            let duplicate = seen.contains(&id);
            acs.push(Ac { id: id.clone(), text: js_trim(&m[2]).to_string(), duplicate });
            seen.push(id);
        }
    }
    acs
}

#[derive(Clone, Debug)]
pub struct Via {
    pub kind: String,
    pub r#ref: String,
}

/// "- AC-01: cmd:test, test:TestAC01_login" / "- AC-02 → manual: 打开设置页切换主题"
pub fn parse_verification_map(md: &str) -> Map<Vec<Via>> {
    static LINE: OnceLock<Regex> = OnceLock::new();
    static MANUAL: OnceLock<Regex> = OnceLock::new();
    static SPLIT: OnceLock<Regex> = OnceLock::new();
    static TOKEN: OnceLock<Regex> = OnceLock::new();
    let line_re = LINE.get_or_init(|| {
        Regex::new(&format!(r"^{WS}*[-*]{WS}*\**(AC-[0-9]+)\**{WS}*(?:[:：]|->|→|=>){WS}*({DOT}*)$")).unwrap()
    });
    let manual_re = MANUAL.get_or_init(|| Regex::new(&format!(r"(?:^|{WS}|[,;，；])manual:")).unwrap());
    let split_re = SPLIT.get_or_init(|| Regex::new(&format!(r"(?:{WS}|[,;，；])+")).unwrap());
    let token_re = TOKEN.get_or_init(|| Regex::new(&format!(r"^(cmd|test|review):({DOT}*)$")).unwrap());

    let s = parse_sections(md);
    let body = s.get("verification").cloned().unwrap_or_default();
    let mut map: Map<Vec<Via>> = Map::new();
    for line in body.split('\n') {
        let m = match line_re.captures(line) {
            Some(m) => m,
            None => continue,
        };
        let mut via = Vec::new();
        let mut rest = js_trim(&m[2]).to_string();
        let mut manual: Option<String> = None;
        if let Some(found) = manual_re.find(&rest) {
            let start = found.start() + rest[found.start()..].find("manual:").unwrap();
            manual = Some(js_trim(&rest[start + "manual:".len()..]).to_string());
            rest.truncate(start);
        }
        for tok in split_re.split(&rest).filter(|t| !t.is_empty()) {
            if let Some(t) = token_re.captures(tok) {
                via.push(Via { kind: t[1].to_string(), r#ref: t[2].to_string() });
            } else if tok == "review" {
                via.push(Via { kind: "review".into(), r#ref: String::new() });
            }
        }
        if let Some(r) = manual {
            via.push(Via { kind: "manual".into(), r#ref: r });
        }
        let id = m[1].to_string();
        match map.get_mut(&id) {
            Some(v) => v.extend(via),
            None => map.set(id, via),
        }
    }
    map
}

pub fn missing_sections(md: &str, required: &[&str]) -> Vec<String> {
    let s = parse_sections(md);
    required.iter().filter(|k| !s.contains(k)).map(|k| k.to_string()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn headings() {
        assert_eq!(match_h2("## 目标 (Goal)").as_deref(), Some("目标 (Goal)"));
        assert_eq!(match_h2("##   ").as_deref(), Some(" "));
        assert_eq!(match_h2("## "), None);
        assert_eq!(match_h2("##x"), None);
        assert_eq!(section_key("目标 (Goal)  "), "goal");
        assert_eq!(section_key("目标 (a (Goal)"), "a (goal");
        assert_eq!(section_key("Goal ()"), "goal ()");
    }

    #[test]
    fn checkboxes() {
        assert_eq!(uncheck_boxes("- [x] a\n  * [X] b\n+ [x] c\nt - [x] d\n-\n[x] e"), "- [ ] a\n  * [ ] b\n+ [x] c\nt - [x] d\n-\n[ ] e");
    }
}
