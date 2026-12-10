//! Minimal YAML subset parser for Nexum Spec config files (a line-for-line port of the JS
//! tool's parser, including its error messages and quirks).
//!
//! Supported: block mappings and sequences (including `- key: value` items), flow
//! sequences/mappings, single/double quoted strings, numbers, booleans, null/~, comments, and
//! literal (|) / folded (>) block scalars. Rejected: anchors, aliases, tags.

use crate::util::{is_ws, js_trim, js_trim_end, js_trim_start};
use crate::value::{parse_json, Obj, Value};

#[derive(Debug)]
pub struct YamlError(pub String);

fn err<T>(msg: impl Into<String>, line: usize) -> Result<T, YamlError> {
    let msg = msg.into();
    Err(YamlError(if line > 0 { format!("{msg} (line {line})") } else { msg }))
}

type R<T> = Result<T, YamlError>;

#[derive(Clone)]
struct Line {
    indent: usize,
    text: String,
    no: usize,
}

fn leading_spaces(s: &str) -> usize {
    s.chars().take_while(|&c| c == ' ').count()
}

fn strip_comment(text: &str) -> String {
    let t: Vec<char> = text.chars().collect();
    let mut quote: Option<char> = None;
    let mut i = 0;
    while i < t.len() {
        let c = t[i];
        if let Some(q) = quote {
            if c == '\\' && q == '"' {
                i += 2;
                continue;
            }
            if c == q {
                quote = None;
            }
            i += 1;
            continue;
        }
        if c == '"' || c == '\'' {
            quote = Some(c);
            i += 1;
            continue;
        }
        if c == '#' && (i == 0 || is_ws(t[i - 1])) {
            return t[..i].iter().collect();
        }
        i += 1;
    }
    text.to_string()
}

fn tokenize(src: &str) -> R<(Vec<Line>, Vec<String>)> {
    let normalized = src.replace("\r\n", "\n").replace('\r', "\n");
    let raw: Vec<String> = normalized.split('\n').map(String::from).collect();
    let mut lines = Vec::new();
    for (i, r) in raw.iter().enumerate() {
        if js_trim(r) == "---" && lines.is_empty() {
            continue;
        }
        let lead: String = r.chars().take_while(|&c| is_ws(c)).collect();
        if lead.contains('\t') {
            return err("tabs are not allowed for indentation", i + 1);
        }
        let stripped = strip_comment(r);
        let text = js_trim_end(&stripped);
        if js_trim(text).is_empty() {
            continue;
        }
        lines.push(Line { indent: leading_spaces(text), text: js_trim(text).to_string(), no: i + 1 });
    }
    Ok((lines, raw))
}

/// Position (in chars) of the mapping colon (": " or trailing ":") outside quotes/brackets.
fn find_colon(text: &str) -> Option<usize> {
    let t: Vec<char> = text.chars().collect();
    let mut quote: Option<char> = None;
    let mut depth: i64 = 0;
    let mut i = 0;
    while i < t.len() {
        let c = t[i];
        if let Some(q) = quote {
            if c == '\\' && q == '"' {
                i += 2;
                continue;
            }
            if c == q {
                quote = None;
            }
            i += 1;
            continue;
        }
        if c == '"' || c == '\'' {
            if i == 0 || depth > 0 || is_ws(t[i - 1]) || matches!(t[i - 1], ':' | '[' | '{' | ',') {
                quote = Some(c);
            }
            i += 1;
            continue;
        }
        if c == '[' || c == '{' {
            depth += 1;
        } else if c == ']' || c == '}' {
            depth -= 1;
        } else if c == ':' && depth == 0 && (i == t.len() - 1 || t[i + 1] == ' ') {
            return Some(i);
        }
        i += 1;
    }
    None
}

fn char_slice(s: &str, from: usize, to: Option<usize>) -> String {
    let it = s.chars().skip(from);
    match to {
        Some(t) => it.take(t.saturating_sub(from)).collect(),
        None => it.collect(),
    }
}

fn unquote_key(k: &str) -> R<String> {
    let k = js_trim(k);
    if (k.starts_with('"') && k.ends_with('"')) || (k.starts_with('\'') && k.ends_with('\'')) {
        return Ok(parse_scalar(k, 0)?.key());
    }
    Ok(k.to_string())
}

fn is_int(s: &str) -> bool {
    // /^[-+]?(0|[1-9]\d*)$/
    let b = s.strip_prefix(['-', '+']).unwrap_or(s);
    b == "0" || (!b.is_empty() && b.as_bytes()[0] != b'0' && b.bytes().all(|c| c.is_ascii_digit()))
}

fn is_float(s: &str) -> bool {
    // /^[-+]?(\d+\.\d*|\.\d+|\d+)([eE][-+]?\d+)?$/
    let b = s.strip_prefix(['-', '+']).unwrap_or(s).as_bytes();
    let mut i = 0;
    let digits = |i: &mut usize| {
        let st = *i;
        while *i < b.len() && b[*i].is_ascii_digit() {
            *i += 1;
        }
        *i - st
    };
    let int_digits = digits(&mut i);
    if i < b.len() && b[i] == b'.' {
        i += 1;
        let frac = digits(&mut i);
        if int_digits == 0 && frac == 0 {
            return false;
        }
    } else if int_digits == 0 {
        return false;
    }
    if i < b.len() && (b[i] == b'e' || b[i] == b'E') {
        i += 1;
        if i < b.len() && (b[i] == b'-' || b[i] == b'+') {
            i += 1;
        }
        if digits(&mut i) == 0 {
            return false;
        }
    }
    i == b.len()
}

pub fn parse_scalar(s: &str, no: usize) -> R<Value> {
    let s = js_trim(s);
    match s {
        "" | "~" | "null" | "Null" | "NULL" => return Ok(Value::Null),
        "true" | "True" | "TRUE" => return Ok(Value::Bool(true)),
        "false" | "False" | "FALSE" => return Ok(Value::Bool(false)),
        _ => {}
    }
    let len16 = s.encode_utf16().count();
    if s.starts_with('"') {
        if !s.ends_with('"') || len16 < 2 {
            return err(format!("unterminated string: {s}"), no);
        }
        return parse_json(&s.replace("\\'", "'")).map_err(YamlError);
    }
    if s.starts_with('\'') {
        if !s.ends_with('\'') || len16 < 2 {
            return err(format!("unterminated string: {s}"), no);
        }
        return Ok(Value::Str(s[1..s.len() - 1].replace("''", "'")));
    }
    if s.starts_with('[') || s.starts_with('{') {
        return parse_flow(s, no);
    }
    if s.starts_with('&') || s.starts_with('*') || s.starts_with('!') {
        return err(format!("anchors, aliases and tags are not supported: {s}"), no);
    }
    if is_int(s) || is_float(s) {
        return Ok(Value::Num(s.parse::<f64>().unwrap_or(f64::NAN)));
    }
    Ok(Value::Str(s.to_string()))
}

struct Flow<'a> {
    s: Vec<char>,
    i: usize,
    src: &'a str,
    no: usize,
}

impl Flow<'_> {
    fn ws(&mut self) {
        while self.i < self.s.len() && is_ws(self.s[self.i]) {
            self.i += 1;
        }
    }
    fn at(&self, c: char) -> bool {
        self.i < self.s.len() && self.s[self.i] == c
    }
    fn value(&mut self) -> R<Value> {
        self.ws();
        if self.at('[') {
            self.i += 1;
            let mut arr = Vec::new();
            self.ws();
            if self.at(']') {
                self.i += 1;
                return Ok(Value::Arr(arr));
            }
            loop {
                arr.push(self.value()?);
                self.ws();
                if self.at(',') {
                    self.i += 1;
                    self.ws();
                    if self.at(']') {
                        self.i += 1;
                        return Ok(Value::Arr(arr));
                    }
                    continue;
                }
                if self.at(']') {
                    self.i += 1;
                    return Ok(Value::Arr(arr));
                }
                return err(format!("bad flow sequence: {}", self.src), self.no);
            }
        }
        if self.at('{') {
            self.i += 1;
            let mut obj = Obj::new();
            self.ws();
            if self.at('}') {
                self.i += 1;
                return Ok(Value::Obj(obj));
            }
            loop {
                self.ws();
                let start = self.i;
                let mut quote: Option<char> = None;
                while self.i < self.s.len() {
                    let c = self.s[self.i];
                    if let Some(q) = quote {
                        if c == q {
                            quote = None;
                        }
                        self.i += 1;
                        continue;
                    }
                    if c == '"' || c == '\'' {
                        quote = Some(c);
                        self.i += 1;
                        continue;
                    }
                    if c == ':' {
                        break;
                    }
                    self.i += 1;
                }
                if !self.at(':') {
                    return err(format!("bad flow mapping: {}", self.src), self.no);
                }
                let key = unquote_key(&self.s[start..self.i].iter().collect::<String>())?;
                self.i += 1;
                let v = self.value()?;
                obj.set(key, v);
                self.ws();
                if self.at(',') {
                    self.i += 1;
                    self.ws();
                    if self.at('}') {
                        self.i += 1;
                        return Ok(Value::Obj(obj));
                    }
                    continue;
                }
                if self.at('}') {
                    self.i += 1;
                    return Ok(Value::Obj(obj));
                }
                return err(format!("bad flow mapping: {}", self.src), self.no);
            }
        }
        // scalar until , ] }
        let start = self.i;
        let mut quote: Option<char> = None;
        while self.i < self.s.len() {
            let c = self.s[self.i];
            if let Some(q) = quote {
                if c == '\\' && q == '"' {
                    self.i += 2;
                    continue;
                }
                if c == q {
                    quote = None;
                }
                self.i += 1;
                continue;
            }
            if c == '"' || c == '\'' {
                quote = Some(c);
                self.i += 1;
                continue;
            }
            if c == ',' || c == ']' || c == '}' {
                break;
            }
            self.i += 1;
        }
        let end = self.i.min(self.s.len());
        parse_scalar(&self.s[start..end].iter().collect::<String>(), self.no)
    }
}

fn parse_flow(s: &str, no: usize) -> R<Value> {
    let mut f = Flow { s: s.chars().collect(), i: 0, src: s, no };
    let v = f.value()?;
    f.ws();
    if f.i != f.s.len() {
        return err(format!("trailing characters in flow value: {s}"), no);
    }
    Ok(v)
}

fn is_block_indicator(s: &str) -> bool {
    // /^[|>][+-]?$/
    let b = s.as_bytes();
    (b.len() == 1 || (b.len() == 2 && (b[1] == b'+' || b[1] == b'-'))) && (b[0] == b'|' || b[0] == b'>')
}

fn is_seq_item(text: &str) -> bool {
    text.starts_with("- ") || text == "-"
}

struct Parser {
    lines: Vec<Line>,
    raw: Vec<String>,
    pos: usize,
}

impl Parser {
    fn block_scalar(&mut self, indicator: &str, parent_indent: usize, line_no: usize) -> String {
        let mut out: Vec<String> = Vec::new();
        let mut i = line_no;
        let mut block_indent: Option<usize> = None;
        while i < self.raw.len() {
            let r = &self.raw[i];
            if js_trim(r).is_empty() {
                out.push(String::new());
                i += 1;
                continue;
            }
            let ind = leading_spaces(r);
            if ind <= parent_indent {
                break;
            }
            let bi = *block_indent.get_or_insert(ind);
            out.push(char_slice(r, ind.min(bi), None));
            i += 1;
        }
        while out.last().is_some_and(|l| l.is_empty()) {
            out.pop();
        }
        while self.pos < self.lines.len() && self.lines[self.pos].no <= i {
            self.pos += 1;
        }
        let keep = indicator.contains('+');
        let joined = out.join("\n");
        let text = if indicator.starts_with('>') { fold(&joined) } else { joined };
        if keep || text.is_empty() {
            text
        } else {
            text + "\n"
        }
    }

    fn value_after(&mut self, rest: &str, line: &Line, parent_indent: usize) -> R<Value> {
        if rest.is_empty() {
            if let Some(next) = self.lines.get(self.pos) {
                if next.indent > parent_indent || (next.indent == parent_indent && is_seq_item(&next.text)) {
                    let ni = next.indent;
                    return self.block(ni);
                }
            }
            return Ok(Value::Null);
        }
        if is_block_indicator(rest) {
            return Ok(Value::Str(self.block_scalar(rest, parent_indent, line.no)));
        }
        parse_scalar(rest, line.no)
    }

    fn mapping(&mut self, indent: usize, first: Line) -> R<Value> {
        let mut obj = Obj::new();
        let mut line = first;
        loop {
            let ci = match find_colon(&line.text) {
                Some(ci) => ci,
                None => return err(format!("expected \"key: value\", got: {}", line.text), line.no),
            };
            let key = unquote_key(&char_slice(&line.text, 0, Some(ci)))?;
            if obj.contains(&key) {
                return err(format!("duplicate key: {key}"), line.no);
            }
            let rest = js_trim(&char_slice(&line.text, ci + 1, None)).to_string();
            self.pos += 1;
            let v = self.value_after(&rest, &line, indent)?;
            obj.set(key, v);
            let next = match self.lines.get(self.pos) {
                None => return Ok(Value::Obj(obj)),
                Some(n) => n.clone(),
            };
            if next.indent < indent {
                return Ok(Value::Obj(obj));
            }
            if next.indent > indent {
                return err("unexpected indentation", next.no);
            }
            if is_seq_item(&next.text) {
                return Ok(Value::Obj(obj));
            }
            line = next;
        }
    }

    fn sequence(&mut self, indent: usize) -> R<Value> {
        let mut arr = Vec::new();
        loop {
            let line = match self.lines.get(self.pos) {
                Some(l) if l.indent == indent && is_seq_item(&l.text) => l.clone(),
                _ => return Ok(Value::Arr(arr)),
            };
            let after_dash = if line.text == "-" { String::new() } else { char_slice(&line.text, 2, None) };
            let content = js_trim(&after_dash).to_string();
            if content.is_empty() {
                self.pos += 1;
                match self.lines.get(self.pos) {
                    Some(next) if next.indent > indent => {
                        let ni = next.indent;
                        arr.push(self.block(ni)?);
                    }
                    _ => arr.push(Value::Null),
                }
                continue;
            }
            let lead = after_dash.chars().count() - js_trim_start(&after_dash).chars().count();
            let item_indent = indent + 2 + lead;
            let starts_quote = content.starts_with(['"', '\'', '[', '{']);
            if find_colon(&content).is_some() && !starts_quote {
                let virt = Line { indent: item_indent, text: content, no: line.no };
                self.lines[self.pos] = virt.clone();
                arr.push(self.mapping(item_indent, virt)?);
            } else if content.starts_with("- ") {
                self.lines[self.pos] = Line { indent: item_indent, text: content, no: line.no };
                arr.push(self.sequence(item_indent)?);
            } else {
                self.pos += 1;
                if is_block_indicator(&content) {
                    arr.push(Value::Str(self.block_scalar(&content, indent, line.no)));
                } else {
                    arr.push(parse_scalar(&content, line.no)?);
                }
            }
        }
    }

    fn block(&mut self, _indent: usize) -> R<Value> {
        let line = match self.lines.get(self.pos) {
            None => return Ok(Value::Null),
            Some(l) => l.clone(),
        };
        if is_seq_item(&line.text) {
            return self.sequence(line.indent);
        }
        if find_colon(&line.text).is_none() {
            self.pos += 1;
            return parse_scalar(&line.text, line.no);
        }
        self.mapping(line.indent, line)
    }
}

/// `text.replace(/([^\n])\n(?=[^\n ])/g, '$1 ')`
fn fold(text: &str) -> String {
    let c: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len());
    for i in 0..c.len() {
        if c[i] == '\n' && i > 0 && c[i - 1] != '\n' && i + 1 < c.len() && c[i + 1] != '\n' && c[i + 1] != ' ' {
            out.push(' ');
        } else {
            out.push(c[i]);
        }
    }
    out
}

pub fn parse_yaml(src: &str) -> R<Value> {
    let (lines, raw) = tokenize(src)?;
    if lines.is_empty() {
        return Ok(Value::Null);
    }
    let first = lines[0].indent;
    let mut p = Parser { lines, raw, pos: 0 };
    let root = p.block(first)?;
    if p.pos < p.lines.len() {
        let l = &p.lines[p.pos];
        return err(format!("unexpected content: {}", l.text), l.no);
    }
    Ok(root)
}

// ---- emitting ----------------------------------------------------------------------------------

fn plain_ok(s: &str) -> bool {
    if s.is_empty() || s.starts_with('-') || s.ends_with(':') || s.contains(": ") {
        return false;
    }
    if !s.chars().all(|c| c.is_ascii_alphanumeric() || "_./@+-:~".contains(c)) {
        return false;
    }
    // must read back as the same string
    matches!(parse_scalar(s, 0), Ok(Value::Str(ref x)) if x == s)
}

fn scalar(v: &Value) -> String {
    match v {
        Value::Undefined | Value::Null => "null".into(),
        Value::Bool(b) => b.to_string(),
        Value::Num(_) => crate::value::to_json(v),
        Value::Str(s) => {
            if plain_ok(s) {
                s.clone()
            } else {
                crate::value::quote_json(s)
            }
        }
        Value::WStr(_) => crate::value::to_json(v),
        Value::Arr(a) if a.is_empty() => "[]".into(),
        Value::Obj(o) if o.is_empty() => "{}".into(),
        _ => unreachable!(),
    }
}

fn is_block(v: &Value) -> bool {
    matches!(v, Value::Arr(a) if !a.is_empty()) || matches!(v, Value::Obj(o) if o.iter().any(|(_, x)| !x.is_undefined()))
}

fn emit_obj(out: &mut String, o: &crate::value::Obj, indent: usize, first_inline: bool) {
    let mut first = true;
    for (k, v) in o.iter() {
        if v.is_undefined() {
            continue;
        }
        if !(first && first_inline) {
            out.push_str(&" ".repeat(indent));
        }
        first = false;
        out.push_str(&scalar(&Value::Str(k.clone())));
        out.push(':');
        if is_block(v) {
            out.push('\n');
            emit(out, v, indent + 2);
        } else {
            out.push(' ');
            out.push_str(&scalar(v));
            out.push('\n');
        }
    }
}

fn emit(out: &mut String, v: &Value, indent: usize) {
    match v {
        Value::Obj(o) => emit_obj(out, o, indent, false),
        Value::Arr(a) => {
            for item in a {
                out.push_str(&" ".repeat(indent));
                out.push_str("- ");
                match item {
                    Value::Obj(o) if is_block(item) => emit_obj(out, o, indent + 2, true),
                    Value::Arr(_) if is_block(item) => {
                        out.push('\n');
                        emit(out, item, indent + 2);
                    }
                    _ => {
                        out.push_str(&scalar(item));
                        out.push('\n');
                    }
                }
            }
        }
        _ => {
            out.push_str(&" ".repeat(indent));
            out.push_str(&scalar(v));
            out.push('\n');
        }
    }
}

/// Block-style YAML that `parse_yaml` reads back to the same value.
pub fn to_yaml(v: &Value) -> String {
    let mut out = String::new();
    emit(&mut out, v, 0);
    out
}

#[cfg(test)]
mod emit_tests {
    use super::*;
    use crate::value::{parse_json, to_json};

    #[test]
    fn round_trip() {
        let v = parse_json(
            r#"{"kind":"nexum.task","version":1,"title":"充值回调: 幂等 #1","n":null,"e":[],"o":{},"t":"true","num":"010",
               "list":[{"id":"backend","remote":"git@github.com:x/y.git","nested":{"a":[1,2]}},"plain",["x","y"]],
               "multi":"a\nb","dash":"-x","sp":" lead"}"#,
        )
        .unwrap();
        let y = to_yaml(&v);
        assert_eq!(to_json(&parse_yaml(&y).unwrap()), to_json(&v), "{y}");
    }
}

#[cfg(test)]
mod vector_tests {
    use super::*;
    use crate::value::{parse_json, to_json};

    /// tests/vectors/yaml.json: generated from the 0.1.0 JS parser.
    #[test]
    fn yaml_vectors() {
        let v = parse_json(include_str!("../../tests/vectors/yaml.json")).unwrap();
        for c in v.get("cases").as_arr().unwrap() {
            let name = c.get("name").js_string();
            let got = parse_yaml(&c.get("yaml").js_string());
            if c.get("error").is_undefined() {
                assert_eq!(to_json(&got.unwrap_or_else(|e| panic!("{name}: {}", e.0))), to_json(c.get("value")), "{name}");
            } else {
                let msg = got.err().unwrap_or_else(|| panic!("{name}: expected an error")).0;
                let want = match c.get("line") {
                    Value::Num(n) => format!("{} (line {})", c.get("error").js_string(), n),
                    _ => c.get("error").js_string(),
                };
                assert_eq!(msg, want, "{name}");
            }
        }
    }
}
