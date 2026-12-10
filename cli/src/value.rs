//! A JavaScript-like value model. The tool's files (contract.json, evidence.json, the lock) and
//! its output must stay byte-identical to what the original JS implementation produced, so this
//! module reproduces the observable parts of JS semantics the tool relies on: property order
//! (integer-like keys first), `JSON.stringify(v, null, 2)`, `JSON.parse`, `String(v)`,
//! truthiness, strict equality and default (UTF-16 code unit) string ordering.

use std::cmp::Ordering;
use std::fmt::Write as _;

use crate::error::Error;

#[derive(Clone, Debug)]
pub enum Value {
    Undefined,
    Null,
    Bool(bool),
    Num(f64),
    Str(String),
    /// A string that is not valid Unicode (contains a lone surrogate), kept as UTF-16 units.
    WStr(Vec<u16>),
    Arr(Vec<Value>),
    Obj(Obj),
}

pub static UNDEFINED: Value = Value::Undefined;

/// An ordered map with JS own-property order: array-index keys ascending, then the rest in
/// insertion order. Re-assigning an existing key keeps its position.
#[derive(Clone, Debug, Default)]
pub struct Map<V> {
    entries: Vec<(String, V)>,
}

pub type Obj = Map<Value>;

fn array_index(k: &str) -> Option<u32> {
    if k.is_empty() || k.len() > 10 || !k.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    if k.len() > 1 && k.starts_with('0') {
        return None;
    }
    let n: u64 = k.parse().ok()?;
    if n < 4_294_967_295 {
        Some(n as u32)
    } else {
        None
    }
}

impl<V> Map<V> {
    pub fn new() -> Self {
        Map { entries: Vec::new() }
    }
    pub fn get(&self, k: &str) -> Option<&V> {
        self.entries.iter().find(|(key, _)| key == k).map(|(_, v)| v)
    }
    pub fn get_mut(&mut self, k: &str) -> Option<&mut V> {
        self.entries.iter_mut().find(|(key, _)| key == k).map(|(_, v)| v)
    }
    pub fn contains(&self, k: &str) -> bool {
        self.entries.iter().any(|(key, _)| key == k)
    }
    pub fn set(&mut self, k: impl Into<String>, v: V) {
        let k = k.into();
        if let Some(slot) = self.get_mut(&k) {
            *slot = v;
            return;
        }
        match array_index(&k) {
            Some(n) => {
                let pos = self
                    .entries
                    .iter()
                    .position(|(key, _)| match array_index(key) {
                        Some(m) => m > n,
                        None => true,
                    })
                    .unwrap_or(self.entries.len());
                self.entries.insert(pos, (k, v));
            }
            None => self.entries.push((k, v)),
        }
    }
    pub fn remove(&mut self, k: &str) -> Option<V> {
        let pos = self.entries.iter().position(|(key, _)| key == k)?;
        Some(self.entries.remove(pos).1)
    }
    pub fn keys(&self) -> impl Iterator<Item = &String> {
        self.entries.iter().map(|(k, _)| k)
    }
    pub fn iter(&self) -> impl Iterator<Item = (&String, &V)> {
        self.entries.iter().map(|(k, v)| (k, v))
    }
    pub fn len(&self) -> usize {
        self.entries.len()
    }
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}

impl Obj {
    pub fn with(mut self, k: &str, v: impl Into<Value>) -> Self {
        self.set(k, v.into());
        self
    }
}

impl From<&str> for Value {
    fn from(s: &str) -> Self {
        Value::Str(s.to_string())
    }
}
impl From<String> for Value {
    fn from(s: String) -> Self {
        Value::Str(s)
    }
}
impl From<bool> for Value {
    fn from(b: bool) -> Self {
        Value::Bool(b)
    }
}
impl From<f64> for Value {
    fn from(n: f64) -> Self {
        Value::Num(n)
    }
}
impl From<i64> for Value {
    fn from(n: i64) -> Self {
        Value::Num(n as f64)
    }
}
impl From<usize> for Value {
    fn from(n: usize) -> Self {
        Value::Num(n as f64)
    }
}
impl From<Obj> for Value {
    fn from(o: Obj) -> Self {
        Value::Obj(o)
    }
}
impl From<Vec<Value>> for Value {
    fn from(a: Vec<Value>) -> Self {
        Value::Arr(a)
    }
}
impl From<Vec<String>> for Value {
    fn from(a: Vec<String>) -> Self {
        Value::Arr(a.into_iter().map(Value::Str).collect())
    }
}
impl<T: Into<Value>> From<Option<T>> for Value {
    fn from(o: Option<T>) -> Self {
        match o {
            Some(v) => v.into(),
            None => Value::Null,
        }
    }
}

impl Value {
    pub fn obj() -> Obj {
        Obj::new()
    }

    pub fn is_undefined(&self) -> bool {
        matches!(self, Value::Undefined)
    }
    pub fn is_nullish(&self) -> bool {
        matches!(self, Value::Undefined | Value::Null)
    }

    /// JS truthiness.
    pub fn truthy(&self) -> bool {
        match self {
            Value::Undefined | Value::Null => false,
            Value::Bool(b) => *b,
            Value::Num(n) => *n != 0.0 && !n.is_nan(),
            Value::Str(s) => !s.is_empty(),
            Value::WStr(w) => !w.is_empty(),
            Value::Arr(_) | Value::Obj(_) => true,
        }
    }

    /// `a || b`
    pub fn or(&self, other: Value) -> Value {
        if self.truthy() {
            self.clone()
        } else {
            other
        }
    }

    pub fn as_str(&self) -> Option<&str> {
        match self {
            Value::Str(s) => Some(s),
            _ => None,
        }
    }
    pub fn as_obj(&self) -> Option<&Obj> {
        match self {
            Value::Obj(o) => Some(o),
            _ => None,
        }
    }
    pub fn as_obj_mut(&mut self) -> Option<&mut Obj> {
        match self {
            Value::Obj(o) => Some(o),
            _ => None,
        }
    }
    pub fn as_arr(&self) -> Option<&Vec<Value>> {
        match self {
            Value::Arr(a) => Some(a),
            _ => None,
        }
    }

    pub fn is_str(&self, s: &str) -> bool {
        matches!(self, Value::Str(x) if x == s)
    }

    /// Lenient property read: `v[key]` for objects, `undefined` for everything else.
    pub fn get(&self, key: &str) -> &Value {
        match self {
            Value::Obj(o) => o.get(key).unwrap_or(&UNDEFINED),
            _ => &UNDEFINED,
        }
    }

    /// Strict property read: like JS, reading a property of `undefined`/`null` is a TypeError.
    pub fn p(&self, key: &str) -> Result<&Value, Error> {
        match self {
            Value::Undefined => Err(Error::Type(format!("Cannot read properties of undefined (reading '{key}')"))),
            Value::Null => Err(Error::Type(format!("Cannot read properties of null (reading '{key}')"))),
            _ => Ok(self.get(key)),
        }
    }

    pub fn p_mut(&mut self, key: &str) -> Result<&mut Value, Error> {
        match self {
            Value::Obj(o) => {
                if !o.contains(key) {
                    o.set(key, Value::Undefined);
                }
                Ok(o.get_mut(key).unwrap())
            }
            Value::Undefined => Err(Error::Type(format!("Cannot read properties of undefined (reading '{key}')"))),
            Value::Null => Err(Error::Type(format!("Cannot read properties of null (reading '{key}')"))),
            _ => Err(Error::Type(format!("Cannot create property '{key}' on a primitive"))),
        }
    }

    /// `obj[key] = value` on an object value.
    pub fn set(&mut self, key: &str, v: impl Into<Value>) -> Result<(), Error> {
        match self {
            Value::Obj(o) => {
                o.set(key, v.into());
                Ok(())
            }
            Value::Undefined | Value::Null => Err(Error::Type(format!(
                "Cannot set properties of {} (setting '{key}')",
                if self.is_undefined() { "undefined" } else { "null" }
            ))),
            _ => Ok(()),
        }
    }

    /// `Object.entries(v)` (own enumerable string-keyed properties).
    pub fn entries(&self) -> Vec<(String, Value)> {
        match self {
            Value::Obj(o) => o.iter().map(|(k, v)| (k.clone(), v.clone())).collect(),
            Value::Arr(a) => a.iter().enumerate().map(|(i, v)| (i.to_string(), v.clone())).collect(),
            Value::Str(s) => s.encode_utf16().enumerate().map(|(i, u)| (i.to_string(), utf16_value(vec![u]))).collect(),
            _ => Vec::new(),
        }
    }

    /// `{ ...v }`
    pub fn spread(&self) -> Obj {
        let mut o = Obj::new();
        for (k, v) in self.entries() {
            o.set(k, v);
        }
        o
    }

    /// `[].concat(v)`
    pub fn concat_list(&self) -> Vec<Value> {
        match self {
            Value::Arr(a) => a.clone(),
            v => vec![v.clone()],
        }
    }

    /// Items of `for (const x of v)` for arrays (and strings); other values are not iterable.
    pub fn iter_items(&self, what: &str) -> Result<Vec<Value>, Error> {
        match self {
            Value::Arr(a) => Ok(a.clone()),
            Value::Str(s) => Ok(s.chars().map(|c| Value::Str(c.to_string())).collect()),
            Value::WStr(w) => Ok(char::decode_utf16(w.iter().copied())
                .map(|r| match r {
                    Ok(c) => Value::Str(c.to_string()),
                    Err(e) => Value::WStr(vec![e.unpaired_surrogate()]),
                })
                .collect()),
            _ => Err(Error::Type(format!("{what} is not iterable"))),
        }
    }

    /// `String(v)` / template literal interpolation.
    pub fn js_string(&self) -> String {
        match self {
            Value::Undefined => "undefined".into(),
            Value::Null => "null".into(),
            Value::Bool(b) => b.to_string(),
            Value::Num(n) => num_to_string(*n),
            Value::Str(s) => s.clone(),
            Value::WStr(w) => String::from_utf16_lossy(w),
            Value::Arr(a) => a
                .iter()
                .map(|v| if v.is_nullish() { String::new() } else { v.js_string() })
                .collect::<Vec<_>>()
                .join(","),
            Value::Obj(_) => "[object Object]".into(),
        }
    }

    /// Property key conversion (`obj[v]`).
    pub fn key(&self) -> String {
        self.js_string()
    }

    /// `ToNumber(v)`
    pub fn to_number(&self) -> f64 {
        match self {
            Value::Undefined => f64::NAN,
            Value::Null => 0.0,
            Value::Bool(b) => {
                if *b {
                    1.0
                } else {
                    0.0
                }
            }
            Value::Num(n) => *n,
            Value::Str(s) => str_to_number(s),
            Value::WStr(_) => f64::NAN,
            Value::Arr(a) => match a.len() {
                0 => 0.0,
                1 => a[0].to_number_via_string(),
                _ => f64::NAN,
            },
            Value::Obj(_) => f64::NAN,
        }
    }
    fn to_number_via_string(&self) -> f64 {
        str_to_number(&self.js_string())
    }
}

fn str_to_number(s: &str) -> f64 {
    let t = crate::util::js_trim(s);
    if t.is_empty() {
        return 0.0;
    }
    if let Some(h) = t.strip_prefix("0x").or_else(|| t.strip_prefix("0X")) {
        return u64::from_str_radix(h, 16).map(|n| n as f64).unwrap_or(f64::NAN);
    }
    match t {
        "Infinity" | "+Infinity" => return f64::INFINITY,
        "-Infinity" => return f64::NEG_INFINITY,
        _ => {}
    }
    if t.chars().all(|c| c.is_ascii_digit() || "+-.eE".contains(c)) {
        t.parse::<f64>().unwrap_or(f64::NAN)
    } else {
        f64::NAN
    }
}

pub fn utf16_value(units: Vec<u16>) -> Value {
    match String::from_utf16(&units) {
        Ok(s) => Value::Str(s),
        Err(_) => Value::WStr(units),
    }
}

/// `a === b`
pub fn strict_eq(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Undefined, Value::Undefined) | (Value::Null, Value::Null) => true,
        (Value::Bool(x), Value::Bool(y)) => x == y,
        (Value::Num(x), Value::Num(y)) => x == y,
        (Value::Str(x), Value::Str(y)) => x == y,
        (Value::WStr(x), Value::WStr(y)) => x == y,
        // Arrays/objects compare by identity in JS; two separately parsed values never match.
        _ => false,
    }
}

/// `a > b` for the values the tool compares (profile levels).
pub fn js_gt(a: &Value, b: &Value) -> bool {
    if let (Value::Str(x), Value::Str(y)) = (a, b) {
        return cmp_utf16(x, y) == Ordering::Greater;
    }
    let (x, y) = (a.to_number(), b.to_number());
    x > y
}

/// `a >= b`
pub fn js_ge(a: &Value, b: &Value) -> bool {
    if let (Value::Str(x), Value::Str(y)) = (a, b) {
        return cmp_utf16(x, y) != Ordering::Less;
    }
    let (x, y) = (a.to_number(), b.to_number());
    x >= y
}

/// Default `Array.prototype.sort` order: UTF-16 code units.
pub fn cmp_utf16(a: &str, b: &str) -> Ordering {
    a.encode_utf16().cmp(b.encode_utf16())
}

// ---- Number#toString ------------------------------------------------------------------

pub fn num_to_string(n: f64) -> String {
    if n.is_nan() {
        return "NaN".into();
    }
    if n == 0.0 {
        return "0".into();
    }
    if n.is_infinite() {
        return if n > 0.0 { "Infinity".into() } else { "-Infinity".into() };
    }
    let neg = n < 0.0;
    // Shortest round-trip digits and exponent, as in ECMAScript Number::toString.
    let e = format!("{:e}", n.abs());
    let (mant, exp) = e.split_once('e').unwrap();
    let digits: String = mant.chars().filter(|c| *c != '.').collect();
    let k = digits.len() as i32;
    let n_exp = exp.parse::<i32>().unwrap() + 1;
    let mut s = String::new();
    if neg {
        s.push('-');
    }
    if k <= n_exp && n_exp <= 21 {
        s.push_str(&digits);
        for _ in 0..(n_exp - k) {
            s.push('0');
        }
    } else if 0 < n_exp && n_exp <= 21 {
        s.push_str(&digits[..n_exp as usize]);
        s.push('.');
        s.push_str(&digits[n_exp as usize..]);
    } else if -6 < n_exp && n_exp <= 0 {
        s.push_str("0.");
        for _ in 0..(-n_exp) {
            s.push('0');
        }
        s.push_str(&digits);
    } else {
        let e1 = n_exp - 1;
        s.push_str(&digits[..1]);
        if k > 1 {
            s.push('.');
            s.push_str(&digits[1..]);
        }
        s.push('e');
        s.push(if e1 < 0 { '-' } else { '+' });
        s.push_str(&e1.abs().to_string());
    }
    s
}

// ---- JSON.stringify(v, null, 2) ---------------------------------------------------------

pub fn to_json(v: &Value) -> String {
    let mut out = String::new();
    write_json(&mut out, v, 0);
    out
}

pub fn quote_json(s: &str) -> String {
    let mut out = String::new();
    write_str_units(&mut out, s.encode_utf16());
    out
}

fn write_str_units(out: &mut String, units: impl Iterator<Item = u16>) {
    let units: Vec<u16> = units.collect();
    out.push('"');
    let mut i = 0;
    while i < units.len() {
        let u = units[i];
        match u {
            0x22 => out.push_str("\\\""),
            0x5c => out.push_str("\\\\"),
            0x08 => out.push_str("\\b"),
            0x0c => out.push_str("\\f"),
            0x0a => out.push_str("\\n"),
            0x0d => out.push_str("\\r"),
            0x09 => out.push_str("\\t"),
            0..=0x1f => {
                let _ = write!(out, "\\u{:04x}", u);
            }
            0xd800..=0xdbff if i + 1 < units.len() && (0xdc00..=0xdfff).contains(&units[i + 1]) => {
                out.push(char::decode_utf16([u, units[i + 1]]).next().unwrap().unwrap());
                i += 1;
            }
            0xd800..=0xdfff => {
                let _ = write!(out, "\\u{:04x}", u);
            }
            _ => out.push(char::from_u32(u as u32).unwrap()),
        }
        i += 1;
    }
    out.push('"');
}

fn indent(out: &mut String, level: usize) {
    for _ in 0..level {
        out.push_str("  ");
    }
}

fn write_json(out: &mut String, v: &Value, level: usize) {
    match v {
        Value::Undefined | Value::Null => out.push_str("null"),
        Value::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
        Value::Num(n) => {
            if n.is_finite() {
                out.push_str(&num_to_string(*n))
            } else {
                out.push_str("null")
            }
        }
        Value::Str(s) => write_str_units(out, s.encode_utf16()),
        Value::WStr(w) => write_str_units(out, w.iter().copied()),
        Value::Arr(a) => {
            if a.is_empty() {
                out.push_str("[]");
                return;
            }
            out.push_str("[\n");
            for (i, item) in a.iter().enumerate() {
                indent(out, level + 1);
                write_json(out, item, level + 1);
                if i + 1 < a.len() {
                    out.push(',');
                }
                out.push('\n');
            }
            indent(out, level);
            out.push(']');
        }
        Value::Obj(o) => {
            let items: Vec<_> = o.iter().filter(|(_, v)| !v.is_undefined()).collect();
            if items.is_empty() {
                out.push_str("{}");
                return;
            }
            out.push_str("{\n");
            for (i, (k, item)) in items.iter().enumerate() {
                indent(out, level + 1);
                write_str_units(out, k.encode_utf16());
                out.push_str(": ");
                write_json(out, item, level + 1);
                if i + 1 < items.len() {
                    out.push(',');
                }
                out.push('\n');
            }
            indent(out, level);
            out.push('}');
        }
    }
}

// ---- JSON.parse ----------------------------------------------------------------------------
// Error messages follow V8 (Node.js >= 20), including positions in UTF-16 code units.

pub fn parse_json(src: &str) -> Result<Value, String> {
    let chars: Vec<char> = src.chars().collect();
    let mut u16pos = Vec::with_capacity(chars.len() + 1);
    let mut acc = 0;
    for c in &chars {
        u16pos.push(acc);
        acc += c.len_utf16();
    }
    u16pos.push(acc);
    let units: Vec<u16> = src.encode_utf16().collect();
    let mut p = JsonParser { s: &chars, i: 0, src, units, u16pos };
    p.ws();
    let v = p.value()?;
    p.ws();
    if p.i < chars.len() {
        return Err(p.at_raw("Unexpected non-whitespace character after JSON"));
    }
    Ok(v)
}

struct JsonParser<'a> {
    s: &'a [char],
    i: usize,
    src: &'a str,
    units: Vec<u16>,
    u16pos: Vec<usize>,
}

const EOS: &str = "Unexpected end of JSON input";

impl JsonParser<'_> {
    fn ws(&mut self) {
        while self.i < self.s.len() && matches!(self.s[self.i], ' ' | '\t' | '\n' | '\r') {
            self.i += 1;
        }
    }
    fn peek(&self) -> Option<char> {
        self.s.get(self.i).copied()
    }
    fn at(&self, message: &str) -> String {
        self.at_raw(&format!("{message} in JSON"))
    }
    /// "<message> at position N (line L column C)"
    fn at_raw(&self, message: &str) -> String {
        let pos = self.u16pos[self.i.min(self.s.len())];
        let (mut line, mut col) = (1, 1);
        let mut k = 0;
        while k < pos {
            let u = self.units[k];
            if u == 0x0d && k + 1 < pos && self.units[k + 1] == 0x0a {
                k += 1;
            }
            if u == 0x0a || u == 0x0d {
                line += 1;
                col = 1;
            } else {
                col += 1;
            }
            k += 1;
        }
        format!("{message} at position {pos} (line {line} column {col})")
    }
    fn unexpected(&self) -> String {
        if self.i >= self.s.len() {
            return EOS.into();
        }
        if matches!(self.src, "NaN" | "Infinity" | "undefined" | "[object Object]") {
            return format!("\"{}\" is not valid JSON", self.src);
        }
        let ch = self.s[self.i];
        let len = self.units.len();
        let pos = self.u16pos[self.i];
        let sub = |a: usize, b: usize| String::from_utf16_lossy(&self.units[a..b.min(len)]);
        if len < 21 {
            format!("Unexpected token '{ch}', \"{}\" is not valid JSON", self.src)
        } else if pos < 10 {
            format!("Unexpected token '{ch}', \"{}\"... is not valid JSON", sub(0, pos + 10))
        } else if pos < len - 10 {
            format!("Unexpected token '{ch}', ...\"{}\"... is not valid JSON", sub(pos - 10, pos + 10))
        } else {
            format!("Unexpected token '{ch}', ...\"{}\" is not valid JSON", sub(pos - 10, len))
        }
    }
    fn lit(&mut self, word: &str, v: Value) -> Result<Value, String> {
        for c in word.chars() {
            if self.peek() != Some(c) {
                return Err(self.unexpected());
            }
            self.i += 1;
        }
        Ok(v)
    }
    fn value(&mut self) -> Result<Value, String> {
        match self.peek() {
            None => Err(EOS.into()),
            Some('{') => {
                self.i += 1;
                let mut o = Obj::new();
                self.ws();
                match self.peek() {
                    Some('}') => {
                        self.i += 1;
                        return Ok(Value::Obj(o));
                    }
                    Some('"') => {}
                    _ => return Err(self.at("Expected property name or '}'")),
                }
                loop {
                    let k = self.string()?;
                    self.ws();
                    if self.peek() != Some(':') {
                        return Err(self.at("Expected ':' after property name"));
                    }
                    self.i += 1;
                    self.ws();
                    let v = self.value()?;
                    o.set(k.key(), v);
                    self.ws();
                    match self.peek() {
                        Some(',') => {
                            self.i += 1;
                            self.ws();
                            if self.peek() != Some('"') {
                                return Err(self.at("Expected double-quoted property name"));
                            }
                        }
                        Some('}') => {
                            self.i += 1;
                            return Ok(Value::Obj(o));
                        }
                        _ => return Err(self.at("Expected ',' or '}' after property value")),
                    }
                }
            }
            Some('[') => {
                self.i += 1;
                let mut a = Vec::new();
                self.ws();
                if self.peek() == Some(']') {
                    self.i += 1;
                    return Ok(Value::Arr(a));
                }
                loop {
                    a.push(self.value()?);
                    self.ws();
                    match self.peek() {
                        Some(',') => {
                            self.i += 1;
                            self.ws();
                        }
                        Some(']') => {
                            self.i += 1;
                            return Ok(Value::Arr(a));
                        }
                        _ => return Err(self.at("Expected ',' or ']' after array element")),
                    }
                }
            }
            Some('"') => self.string(),
            Some('t') => self.lit("true", Value::Bool(true)),
            Some('f') => self.lit("false", Value::Bool(false)),
            Some('n') => self.lit("null", Value::Null),
            Some(c) if c == '-' || c.is_ascii_digit() => self.number(),
            Some(_) => Err(self.unexpected()),
        }
    }
    fn digits(&mut self) -> usize {
        let st = self.i;
        while self.peek().is_some_and(|c| c.is_ascii_digit()) {
            self.i += 1;
        }
        self.i - st
    }
    fn number(&mut self) -> Result<Value, String> {
        let start = self.i;
        if self.peek() == Some('-') {
            self.i += 1;
        }
        match self.peek() {
            Some('0') => {
                self.i += 1;
                if self.peek().is_some_and(|c| c.is_ascii_digit()) {
                    return Err(self.at("Unexpected number"));
                }
            }
            Some(c) if c.is_ascii_digit() => {
                self.digits();
            }
            _ => return Err(self.at("No number after minus sign")),
        }
        if self.peek() == Some('.') {
            self.i += 1;
            if self.digits() == 0 {
                return Err(self.at("Unterminated fractional number"));
            }
        }
        if matches!(self.peek(), Some('e') | Some('E')) {
            self.i += 1;
            if matches!(self.peek(), Some('+') | Some('-')) {
                self.i += 1;
            }
            if self.digits() == 0 {
                return Err(self.at("Exponent part is missing a number"));
            }
        }
        let text: String = self.s[start..self.i].iter().collect();
        Ok(Value::Num(text.parse::<f64>().unwrap_or(f64::NAN)))
    }
    fn string(&mut self) -> Result<Value, String> {
        self.i += 1; // opening quote
        let mut units: Vec<u16> = Vec::new();
        loop {
            let c = match self.peek() {
                None => return Err(self.at("Unterminated string")),
                Some(c) => c,
            };
            match c {
                '"' => {
                    self.i += 1;
                    return Ok(utf16_value(units));
                }
                '\\' => {
                    self.i += 1;
                    let e = match self.peek() {
                        None => return Err(EOS.into()),
                        Some(e) => e,
                    };
                    match e {
                        '"' => units.push(0x22),
                        '\\' => units.push(0x5c),
                        '/' => units.push(0x2f),
                        'b' => units.push(0x08),
                        'f' => units.push(0x0c),
                        'n' => units.push(0x0a),
                        'r' => units.push(0x0d),
                        't' => units.push(0x09),
                        'u' => {
                            let mut u: u16 = 0;
                            for _ in 0..4 {
                                self.i += 1;
                                match self.peek().and_then(|h| h.to_digit(16)) {
                                    Some(d) => u = u * 16 + d as u16,
                                    None => {
                                        return Err(self.at("Bad Unicode escape"))
                                    }
                                }
                            }
                            units.push(u);
                        }
                        _ => return Err(self.at("Bad escaped character")),
                    }
                    self.i += 1;
                }
                c if (c as u32) < 0x20 => return Err(self.at("Bad control character in string literal")),
                c => {
                    let mut buf = [0u16; 2];
                    units.extend_from_slice(c.encode_utf16(&mut buf));
                    self.i += 1;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_print_like_js() {
        for (n, s) in [
            (1.0, "1"),
            (0.5, "0.5"),
            (1e21, "1e+21"),
            (1e20, "100000000000000000000"),
            (1.5e-7, "1.5e-7"),
            (0.000001, "0.000001"),
            (-7.0, "-7"),
            (123.456, "123.456"),
            (-0.0, "0"),
        ] {
            assert_eq!(num_to_string(n), s);
        }
    }

    #[test]
    fn json_round_trip_keeps_order_and_surrogates() {
        let v = parse_json(r#"{"b":1,"2":2,"a":"\ud800x","1":[true,null]}"#).unwrap();
        assert_eq!(
            to_json(&v),
            "{\n  \"1\": [\n    true,\n    null\n  ],\n  \"2\": 2,\n  \"b\": 1,\n  \"a\": \"\\ud800x\"\n}"
        );
    }
}
