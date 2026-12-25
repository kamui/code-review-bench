//! JSON read and written as Python's `json` module does, for hashes, retry payloads and diagnostics that
//! depend on its spelling.
//!
//! Reading follows `json.loads` with the C scanner of Python 3.13 and later: `NaN`, `Infinity` and
//! `-Infinity` are accepted, integers keep every digit up to Python's 4300-digit limit, and a repeated key
//! keeps its first position and last value, as `dict` does. Error messages and positions are those of
//! `json.JSONDecodeError`. A lone surrogate escape, which Python keeps in a `str`, is refused, except that
//! `loads_os_text` reads the `os.fsdecode` text of a name that is not UTF-8 as [`Value::OsText`] or [`Key::OsText`].
//!
//! Writing follows `json.dumps`: `ensure_ascii`, `indent`, `separators` and `sort_keys`, with `float.__repr__`
//! spelling and `NaN`, `Infinity` and `-Infinity` for non-finite numbers. An `OsText` value or key is written
//! with the `\udcXX` escapes of its `surrogateescape` text.

use crate::pytext;
use std::collections::{HashMap, HashSet};
use std::fmt::Write as _;

#[derive(Clone, Debug)]
pub enum Value {
    Null,
    Bool(bool),
    /// Decimal digits with an optional leading `-`, never `-0`.
    Int(String),
    Float(f64),
    Str(String),
    /// A `str` that `os.fsdecode` made from bytes that are not UTF-8, as [`Value::os_text`] builds it.
    OsText(OsText),
    Array(Vec<Value>),
    Object(Object),
}

/// Bytes that are not UTF-8, standing for the `str` Python decodes from them with `surrogateescape`: each byte
/// outside a valid sequence is a lone surrogate U+DC80..U+DCFF, which `json.dumps` writes as `\udcXX`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OsText(Vec<u8>);

impl OsText {
    pub fn as_bytes(&self) -> &[u8] {
        &self.0
    }

    fn points(&self) -> Vec<u32> {
        pytext::surrogateescape(&self.0)
    }
}

/// A `dict` key: a `str`, which may be the `os.fsdecode` text of bytes that are not UTF-8.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Key {
    Str(String),
    OsText(OsText),
}

impl Key {
    /// `os.fsdecode(raw)`, as [`Value::os_text`] reads it.
    pub fn os_text(raw: &[u8]) -> Self {
        match std::str::from_utf8(raw) {
            Ok(text) => Self::Str(text.to_string()),
            Err(_) => Self::OsText(OsText(raw.to_vec())),
        }
    }

    /// `os.fsencode(key)`. Distinct keys have distinct bytes, because an `OsText` is never UTF-8.
    pub fn os_bytes(&self) -> &[u8] {
        match self {
            Self::Str(text) => text.as_bytes(),
            Self::OsText(text) => text.as_bytes(),
        }
    }

    fn points(&self) -> Vec<u32> {
        match self {
            Self::Str(text) => text.chars().map(u32::from).collect(),
            Self::OsText(text) => text.points(),
        }
    }

    /// Python's `str` order, by code point.
    fn py_cmp(&self, other: &Self) -> std::cmp::Ordering {
        match (self, other) {
            (Self::Str(left), Self::Str(right)) => left.cmp(right),
            _ => self.points().cmp(&other.points()),
        }
    }

    fn py_repr(&self) -> String {
        match self {
            Self::Str(text) => pytext::repr_str(text),
            Self::OsText(text) => pytext::repr(&text.points()),
        }
    }
}

impl From<Key> for Value {
    fn from(key: Key) -> Self {
        match key {
            Key::Str(text) => Self::Str(text),
            Key::OsText(text) => Self::OsText(text),
        }
    }
}

/// A `dict`: keys are unique and keep the position of their first occurrence.
#[derive(Clone, Debug, Default)]
pub struct Object {
    entries: Vec<(Key, Value)>,
    /// Each key's position, by its `os.fsencode` bytes, once there are more than [`SCANNED`] keys.
    index: Option<HashMap<Vec<u8>, usize>>,
}

/// The most keys an object finds by comparing each. Nearly every object of a record has fewer, and an index would
/// copy every key of each one parsed or cloned.
const SCANNED: usize = 16;

impl Object {
    pub fn get(&self, key: &str) -> Option<&Value> {
        self.get_key(key.as_bytes())
    }

    /// The value at the key whose `os.fsencode` bytes are `raw`.
    pub fn get_key(&self, raw: &[u8]) -> Option<&Value> {
        self.position(raw).map(|position| &self.entries[position].1)
    }

    pub fn get_mut(&mut self, key: &str) -> Option<&mut Value> {
        self.position(key.as_bytes())
            .map(|position| &mut self.entries[position].1)
    }

    /// The position of the key whose `os.fsencode` bytes are `raw`, so a `str` finds only a UTF-8 key.
    fn position(&self, raw: &[u8]) -> Option<usize> {
        match &self.index {
            Some(index) => index.get(raw).copied(),
            None => self
                .entries
                .iter()
                .position(|(key, _)| key.os_bytes() == raw),
        }
    }

    /// The members of an object whose keys are all UTF-8, as every object is except those `loads_os_text`
    /// reads or `insert_key` builds; [`Object::members`] reads those.
    pub fn iter(&self) -> impl Iterator<Item = (&String, &Value)> {
        self.entries.iter().map(|(key, value)| match key {
            Key::Str(text) => (text, value),
            Key::OsText(_) => panic!("an object with an OsText key is read with Object::members"),
        })
    }

    pub fn members(&self) -> impl Iterator<Item = (&Key, &Value)> {
        self.entries.iter().map(|(key, value)| (key, value))
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// `dict[key] = value`: a new key goes last, an existing one keeps its position.
    pub fn insert(&mut self, key: String, value: Value) {
        self.insert_key(Key::Str(key), value);
    }

    pub fn insert_key(&mut self, key: Key, value: Value) {
        if let Some(position) = self.position(key.os_bytes()) {
            self.entries[position].1 = value;
            return;
        }
        if let Some(index) = &mut self.index {
            index.insert(key.os_bytes().to_vec(), self.entries.len());
        }
        self.entries.push((key, value));
        if self.index.is_none() && self.entries.len() > SCANNED {
            let positions = self.entries.iter().enumerate();
            self.index = Some(
                positions
                    .map(|(position, (key, _))| (key.os_bytes().to_vec(), position))
                    .collect(),
            );
        }
    }
}

impl FromIterator<(String, Value)> for Object {
    fn from_iter<I: IntoIterator<Item = (String, Value)>>(pairs: I) -> Self {
        let mut object = Self::default();
        for (key, value) in pairs {
            object.insert(key, value);
        }
        object
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Duplicates {
    /// As `dict(pairs)` does.
    KeepLast,
    /// Refuse an object that writes a key more than once, as an `object_pairs_hook` that raises would.
    Refuse,
}

#[derive(Debug, PartialEq)]
pub enum ParseError {
    /// `json.JSONDecodeError`.
    Syntax {
        message: String,
        position: usize,
        line: usize,
        column: usize,
    },
    /// The keys one object writes more than once, sorted, under `Duplicates::Refuse`; displayed as
    /// `a, b is written more than once`.
    Duplicates(Vec<String>),
    /// Another `ValueError`, such as Python's integer digit limit.
    Value(String),
}

impl std::fmt::Display for ParseError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Syntax {
                message,
                position,
                line,
                column,
            } => {
                write!(
                    f,
                    "{message}: line {line} column {column} (char {position})"
                )
            }
            Self::Duplicates(keys) => write!(f, "{} is written more than once", keys.join(", ")),
            Self::Value(message) => f.write_str(message),
        }
    }
}

const INT_MAX_STR_DIGITS: usize = 4300;
/// Python's own limit depends on its version and stack size; deeper input is refused here.
const MAX_DEPTH: usize = 1_000;

/// Python's `ValueError` message when `int()` reads more decimal digits than its default limit.
pub fn int_digit_limit(digits: usize) -> Option<String> {
    (digits > INT_MAX_STR_DIGITS).then(|| format!(
        "Exceeds the limit ({INT_MAX_STR_DIGITS} digits) for integer string conversion: value has {digits} digits; use sys.set_int_max_str_digits() to increase the limit"
    ))
}

enum Failure {
    /// The scanner found no value here: Python's `StopIteration`, reported as `Expecting value`.
    NoValue(usize),
    Error(ParseError),
}

struct Parser {
    chars: Vec<char>,
    duplicates: Duplicates,
    os_text: bool,
    depth: usize,
}

pub fn loads(text: &str, duplicates: Duplicates) -> Result<Value, ParseError> {
    parse(text, duplicates, false)
}

/// `loads` for text `json.dumps` wrote from `os.fsdecode` names. A string holding the escapes `\udc80`..`\udcff`,
/// which stand for bytes `surrogateescape` could not decode, is read as the bytes `os.fsencode` makes of it, an
/// [`Value::OsText`] or [`Key::OsText`]. Other lone surrogates are refused, as `os.fsencode` refuses them, and so are
/// escapes of bytes `os.fsdecode` would have decoded, which name the same bytes as other text.
pub fn loads_os_text(text: &str, duplicates: Duplicates) -> Result<Value, ParseError> {
    parse(text, duplicates, true)
}

fn parse(text: &str, duplicates: Duplicates, os_text: bool) -> Result<Value, ParseError> {
    let mut parser = Parser {
        chars: text.chars().collect(),
        duplicates,
        os_text,
        depth: 0,
    };
    if parser.chars.first() == Some(&'\u{feff}') {
        return Err(parser.syntax("Unexpected UTF-8 BOM (decode using utf-8-sig)", 0));
    }
    let start = parser.whitespace(0);
    let (value, end) = match parser.value(start) {
        Ok(found) => found,
        Err(Failure::NoValue(position)) => return Err(parser.syntax("Expecting value", position)),
        Err(Failure::Error(error)) => return Err(error),
    };
    let end = parser.whitespace(end);
    if end != parser.chars.len() {
        return Err(parser.syntax("Extra data", end));
    }
    Ok(value)
}

impl Parser {
    fn syntax(&self, message: &str, position: usize) -> ParseError {
        let before = &self.chars[..position.min(self.chars.len())];
        let line = before.iter().filter(|c| **c == '\n').count() + 1;
        let column = match before.iter().rposition(|c| *c == '\n') {
            Some(newline) => position - newline,
            None => position + 1,
        };
        ParseError::Syntax {
            message: message.to_string(),
            position,
            line,
            column,
        }
    }

    fn fail(&self, message: &str, position: usize) -> Failure {
        Failure::Error(self.syntax(message, position))
    }

    fn at(&self, index: usize) -> Option<char> {
        self.chars.get(index).copied()
    }

    fn whitespace(&self, mut index: usize) -> usize {
        while matches!(self.at(index), Some(' ' | '\t' | '\n' | '\r')) {
            index += 1;
        }
        index
    }

    fn literal(&self, index: usize, word: &str) -> bool {
        (index..)
            .zip(word.chars())
            .all(|(position, expected)| self.at(position) == Some(expected))
    }

    fn value(&mut self, index: usize) -> Result<(Value, usize), Failure> {
        match self.at(index) {
            None => Err(Failure::NoValue(index)),
            Some('"') => {
                let (text, end) = self.string(index + 1)?;
                Ok((text.into(), end))
            }
            Some('{') => self.nested(|parser| parser.object(index + 1)),
            Some('[') => self.nested(|parser| parser.array(index + 1)),
            Some('n') if self.literal(index, "null") => Ok((Value::Null, index + 4)),
            Some('t') if self.literal(index, "true") => Ok((Value::Bool(true), index + 4)),
            Some('f') if self.literal(index, "false") => Ok((Value::Bool(false), index + 5)),
            Some('N') if self.literal(index, "NaN") => Ok((Value::Float(f64::NAN), index + 3)),
            Some('I') if self.literal(index, "Infinity") => {
                Ok((Value::Float(f64::INFINITY), index + 8))
            }
            Some('-') if self.literal(index, "-Infinity") => {
                Ok((Value::Float(f64::NEG_INFINITY), index + 9))
            }
            Some(_) => self.number(index),
        }
    }

    fn nested(
        &mut self,
        parse: impl FnOnce(&mut Self) -> Result<(Value, usize), Failure>,
    ) -> Result<(Value, usize), Failure> {
        self.depth += 1;
        if self.depth > MAX_DEPTH {
            return Err(Failure::Error(ParseError::Value(format!(
                "JSON nests deeper than {MAX_DEPTH} levels"
            ))));
        }
        let result = parse(self);
        self.depth -= 1;
        result
    }

    fn digit(&self, index: usize) -> bool {
        self.at(index).is_some_and(|c| c.is_ascii_digit())
    }

    fn number(&self, start: usize) -> Result<(Value, usize), Failure> {
        let mut index = start;
        if self.at(index) == Some('-') {
            index += 1;
        }
        match self.at(index) {
            Some('1'..='9') => {
                while self.digit(index) {
                    index += 1;
                }
            }
            Some('0') => index += 1,
            _ => return Err(Failure::NoValue(start)),
        }
        let mut float = false;
        if self.at(index) == Some('.') && self.digit(index + 1) {
            float = true;
            index += 2;
            while self.digit(index) {
                index += 1;
            }
        }
        if matches!(self.at(index), Some('e' | 'E')) {
            let exponent = index;
            index += 1;
            if matches!(self.at(index), Some('-' | '+')) {
                index += 1;
            }
            let digits = index;
            while self.digit(index) {
                index += 1;
            }
            if index > digits {
                float = true;
            } else {
                index = exponent;
            }
        }
        let text: String = self.chars[start..index].iter().collect();
        if float {
            let value = text.parse::<f64>().map_err(|error| {
                Failure::Error(ParseError::Value(format!(
                    "cannot read {text} as a float: {error}"
                )))
            })?;
            return Ok((Value::Float(value), index));
        }
        let digits = text.trim_start_matches('-');
        if let Some(message) = int_digit_limit(digits.len()) {
            return Err(Failure::Error(ParseError::Value(message)));
        }
        let normalized = if digits == "0" {
            digits.to_string()
        } else {
            text
        };
        Ok((Value::Int(normalized), index))
    }

    fn hex4(&self, start: usize, error_at: usize) -> Result<u32, Failure> {
        let mut code = 0u32;
        for index in start..start + 4 {
            let digit = self
                .at(index)
                .and_then(|c| c.to_digit(16))
                .ok_or_else(|| self.fail("Invalid \\uXXXX escape", error_at))?;
            code = code * 16 + digit;
        }
        Ok(code)
    }

    /// Python's `scanstring`, from the character after the opening quote.
    fn string(&self, mut end: usize) -> Result<(Key, usize), Failure> {
        let begin = end - 1;
        let length = self.chars.len();
        let mut points: Vec<u32> = Vec::new();
        loop {
            let mut next = end;
            let mut terminator = None;
            while next < length {
                let c = self.chars[next];
                if c == '"' || c == '\\' {
                    terminator = Some(c);
                    break;
                }
                if u32::from(c) <= 0x1F {
                    return Err(self.fail("Invalid control character at", next));
                }
                next += 1;
            }
            let Some(terminator) = terminator else {
                return Err(self.fail("Unterminated string starting at", begin));
            };
            let plain = &self.chars[end..next];
            if terminator == '"' && points.is_empty() {
                return Ok((Key::Str(plain.iter().collect()), next + 1));
            }
            points.extend(plain.iter().map(|c| u32::from(*c)));
            next += 1;
            if terminator == '"' {
                end = next;
                break;
            }
            let Some(escape) = self.at(next) else {
                return Err(self.fail("Unterminated string starting at", begin));
            };
            if escape != 'u' {
                end = next + 1;
                let decoded = match escape {
                    '"' => '"',
                    '\\' => '\\',
                    '/' => '/',
                    'b' => '\u{8}',
                    'f' => '\u{c}',
                    'n' => '\n',
                    'r' => '\r',
                    't' => '\t',
                    _ => return Err(self.fail("Invalid \\escape", end - 2)),
                };
                points.push(u32::from(decoded));
                continue;
            }
            next += 1;
            end = next + 4;
            if end > length {
                return Err(self.fail("Invalid \\uXXXX escape", next - 1));
            }
            let mut code = self.hex4(next, end - 5)?;
            if (0xD800..=0xDBFF).contains(&code)
                && end + 6 < length
                && self.at(end) == Some('\\')
                && self.at(end + 1) == Some('u')
            {
                let low = self.hex4(end + 2, end + 1)?;
                if (0xDC00..=0xDFFF).contains(&low) {
                    code = 0x10000 + ((code - 0xD800) << 10) + (low - 0xDC00);
                    end += 6;
                }
            }
            points.push(code);
        }
        let escaped = |point: u32| self.os_text && (0xDC80..=0xDCFF).contains(&point);
        let mut bytes = Vec::with_capacity(points.len());
        for &point in &points {
            if escaped(point) {
                bytes.push((point - 0xDC00) as u8);
                continue;
            }
            let Some(c) = char::from_u32(point) else {
                return Err(Failure::Error(ParseError::Value(format!(
                    "the string starting at char {begin} holds a lone surrogate \\u{point:04x}"
                ))));
            };
            bytes.extend_from_slice(c.encode_utf8(&mut [0u8; 4]).as_bytes());
        }
        if !points.iter().any(|point| escaped(*point)) {
            let text = String::from_utf8(bytes).expect("encoded from chars");
            return Ok((Key::Str(text), end));
        }
        if pytext::surrogateescape(&bytes) != points {
            return Err(Failure::Error(ParseError::Value(format!(
                "the string starting at char {begin} escapes bytes os.fsdecode would decode"
            ))));
        }
        Ok((Key::OsText(OsText(bytes)), end))
    }

    fn object(&mut self, start: usize) -> Result<(Value, usize), Failure> {
        let mut pairs: Vec<(Key, Value)> = Vec::new();
        let mut index = self.whitespace(start);
        if self.at(index) == Some('}') {
            return Ok((Value::Object(Object::default()), index + 1));
        }
        loop {
            if self.at(index) != Some('"') {
                return Err(self.fail("Expecting property name enclosed in double quotes", index));
            }
            let (key, next) = self.string(index + 1)?;
            index = self.whitespace(next);
            if self.at(index) != Some(':') {
                return Err(self.fail("Expecting ':' delimiter", index));
            }
            index = self.whitespace(index + 1);
            let (value, next) = self.value(index)?;
            pairs.push((key, value));
            index = self.whitespace(next);
            match self.at(index) {
                Some('}') => break,
                Some(',') => {}
                _ => return Err(self.fail("Expecting ',' delimiter", index)),
            }
            let comma = index;
            index = self.whitespace(index + 1);
            if self.at(index) == Some('}') {
                return Err(self.fail("Illegal trailing comma before end of object", comma));
            }
        }
        if self.duplicates == Duplicates::Refuse {
            let mut seen = HashSet::new();
            let mut repeated: Vec<String> = pairs
                .iter()
                .filter(|(key, _)| !seen.insert(key.os_bytes()))
                .map(|(key, _)| pytext::stderr_text(key.os_bytes()))
                .collect();
            repeated.sort();
            repeated.dedup();
            if !repeated.is_empty() {
                return Err(Failure::Error(ParseError::Duplicates(repeated)));
            }
        }
        let mut object = Object::default();
        for (key, value) in pairs {
            object.insert_key(key, value);
        }
        Ok((Value::Object(object), index + 1))
    }

    fn array(&mut self, start: usize) -> Result<(Value, usize), Failure> {
        let mut values = Vec::new();
        let mut index = self.whitespace(start);
        if self.at(index) == Some(']') {
            return Ok((Value::Array(values), index + 1));
        }
        loop {
            let (value, next) = self.value(index)?;
            values.push(value);
            index = self.whitespace(next);
            match self.at(index) {
                Some(']') => break,
                Some(',') => {}
                _ => return Err(self.fail("Expecting ',' delimiter", index)),
            }
            let comma = index;
            index = self.whitespace(index + 1);
            if self.at(index) == Some(']') {
                return Err(self.fail("Illegal trailing comma before end of array", comma));
            }
        }
        Ok((Value::Array(values), index + 1))
    }
}

/// `float.__repr__`: the shortest digits that round-trip, positional for exponents -4 through 15.
pub fn float_repr(value: f64) -> String {
    if value.is_nan() {
        return "nan".to_string();
    }
    if value.is_infinite() {
        return if value > 0.0 { "inf" } else { "-inf" }.to_string();
    }
    let sign = if value.is_sign_negative() { "-" } else { "" };
    // `{:e}` finds how many digits round-trip but rounds an exact tie up; Python's `repr` takes the nearest
    // string of that length and rounds a tie to even, as fixed-precision formatting does.
    let shortest = format!("{:e}", value.abs());
    let length = shortest
        .split('e')
        .next()
        .unwrap_or("")
        .chars()
        .filter(char::is_ascii_digit)
        .count();
    let scientific = format!("{:.*e}", length.saturating_sub(1), value.abs());
    let (mantissa, exponent) = scientific.split_once('e').unwrap_or((&scientific, "0"));
    let digits: String = mantissa.chars().filter(|c| *c != '.').collect();
    let exponent: i32 = exponent.parse().unwrap_or(0);
    let point = exponent + 1;
    let count = digits.len() as i32;
    let body = if point <= -4 || point > 16 {
        let (first, rest) = digits.split_at(1);
        let fraction = if rest.is_empty() {
            String::new()
        } else {
            format!(".{rest}")
        };
        let exponent_sign = if exponent < 0 { '-' } else { '+' };
        format!("{first}{fraction}e{exponent_sign}{:02}", exponent.abs())
    } else if point <= 0 {
        format!("0.{}{digits}", "0".repeat((-point) as usize))
    } else if point >= count {
        format!("{digits}{}.0", "0".repeat((point - count) as usize))
    } else {
        let (whole, fraction) = digits.split_at(point as usize);
        format!("{whole}.{fraction}")
    };
    format!("{sign}{body}")
}

#[derive(Clone, Debug)]
pub struct Dumps {
    pub ensure_ascii: bool,
    /// `indent=n`; `Some(0)` still breaks lines, as in Python.
    pub indent: Option<usize>,
    /// `separators=(item, key)`; the default is `(", ", ": ")`, or `(",", ": ")` with an indent.
    pub separators: Option<(String, String)>,
    pub sort_keys: bool,
}

impl Default for Dumps {
    fn default() -> Self {
        Self {
            ensure_ascii: true,
            indent: None,
            separators: None,
            sort_keys: false,
        }
    }
}

/// `json.dumps(value, ...)`.
pub fn dumps(value: &Value, options: &Dumps) -> String {
    let (item, key) = match &options.separators {
        Some((item, key)) => (item.clone(), key.clone()),
        None if options.indent.is_some() => (",".to_string(), ": ".to_string()),
        None => (", ".to_string(), ": ".to_string()),
    };
    let mut out = String::new();
    write_value(&mut out, value, options, &item, &key, 0);
    out
}

fn write_value(
    out: &mut String,
    value: &Value,
    options: &Dumps,
    item: &str,
    key: &str,
    level: usize,
) {
    match value {
        Value::Null => out.push_str("null"),
        Value::Bool(true) => out.push_str("true"),
        Value::Bool(false) => out.push_str("false"),
        Value::Int(digits) => out.push_str(digits),
        Value::Float(number) if number.is_nan() => out.push_str("NaN"),
        Value::Float(number) if number.is_infinite() => out.push_str(if *number > 0.0 {
            "Infinity"
        } else {
            "-Infinity"
        }),
        Value::Float(number) => out.push_str(&float_repr(*number)),
        Value::Str(text) => write_string(out, text, options),
        Value::OsText(text) => write_points(out, &text.points(), options.ensure_ascii),
        Value::Array(values) if values.is_empty() => out.push_str("[]"),
        Value::Object(object) if object.is_empty() => out.push_str("{}"),
        Value::Array(values) => {
            out.push('[');
            for (position, element) in values.iter().enumerate() {
                separate(out, options, item, level + 1, position == 0);
                write_value(out, element, options, item, key, level + 1);
            }
            close(out, options, level, ']');
        }
        Value::Object(object) => {
            let mut members: Vec<(&Key, &Value)> = object.members().collect();
            if options.sort_keys {
                members.sort_by(|left, right| left.0.py_cmp(right.0));
            }
            out.push('{');
            for (position, (name, member)) in members.into_iter().enumerate() {
                separate(out, options, item, level + 1, position == 0);
                match name {
                    Key::Str(text) => write_string(out, text, options),
                    Key::OsText(text) => write_points(out, &text.points(), options.ensure_ascii),
                }
                out.push_str(key);
                write_value(out, member, options, item, key, level + 1);
            }
            close(out, options, level, '}');
        }
    }
}

fn separate(out: &mut String, options: &Dumps, item: &str, level: usize, first: bool) {
    if !first {
        out.push_str(item);
    }
    if let Some(width) = options.indent {
        out.push('\n');
        out.push_str(&" ".repeat(width * level));
    }
}

fn close(out: &mut String, options: &Dumps, level: usize, bracket: char) {
    if let Some(width) = options.indent {
        out.push('\n');
        out.push_str(&" ".repeat(width * level));
    }
    out.push(bracket);
}

/// `json.dumps(text)` of a string given as code points, such as `os.fsdecode` text whose undecodable bytes
/// `surrogateescape` maps to lone surrogates, which a Rust `String` cannot hold.
pub fn ascii_string(points: &[u32]) -> String {
    let mut out = String::from('"');
    for point in points {
        match char::from_u32(*point) {
            Some(c) => {
                let mut one = String::new();
                write_string(&mut one, c.encode_utf8(&mut [0u8; 4]), &Dumps::default());
                out.push_str(&one[1..one.len() - 1]);
            }
            None => {
                let _ = write!(out, "\\u{point:04x}");
            }
        }
    }
    out.push('"');
    out
}

fn write_string(out: &mut String, text: &str, options: &Dumps) {
    out.push('"');
    let plain = |byte: u8| {
        byte >= b' ' && byte != b'"' && byte != b'\\' && (byte <= b'~' || !options.ensure_ascii)
    };
    if text.bytes().all(plain) {
        out.push_str(text);
    } else {
        for c in text.chars() {
            write_char(out, c, options.ensure_ascii);
        }
    }
    out.push('"');
}

/// A string of code points that may hold lone surrogates. `json.dumps` escapes a surrogate under `ensure_ascii`;
/// without it Python keeps the surrogate, which no UTF-8 text can hold, so it is escaped either way.
fn write_points(out: &mut String, points: &[u32], ensure_ascii: bool) {
    out.push('"');
    for point in points {
        match char::from_u32(*point) {
            Some(c) => write_char(out, c, ensure_ascii),
            None => {
                let _ = write!(out, "\\u{point:04x}");
            }
        }
    }
    out.push('"');
}

fn write_char(out: &mut String, c: char, ensure_ascii: bool) {
    match c {
        '"' => out.push_str("\\\""),
        '\\' => out.push_str("\\\\"),
        '\n' => out.push_str("\\n"),
        '\r' => out.push_str("\\r"),
        '\t' => out.push_str("\\t"),
        '\u{8}' => out.push_str("\\b"),
        '\u{c}' => out.push_str("\\f"),
        c if u32::from(c) < 0x20 || (ensure_ascii && !(' '..='~').contains(&c)) => {
            let mut units = [0u16; 2];
            for unit in c.encode_utf16(&mut units) {
                let _ = write!(out, "\\u{unit:04x}");
            }
        }
        c => out.push(c),
    }
}

impl Value {
    /// `os.fsdecode(raw)`: a `Str` when the bytes are UTF-8, otherwise their `surrogateescape` text.
    pub fn os_text(raw: &[u8]) -> Self {
        Key::os_text(raw).into()
    }

    /// `os.fsencode(value)` of a `str`.
    pub fn os_bytes(&self) -> Option<&[u8]> {
        match self {
            Self::Str(text) => Some(text.as_bytes()),
            Self::OsText(text) => Some(text.as_bytes()),
            _ => None,
        }
    }

    pub fn as_str(&self) -> Option<&str> {
        match self {
            Self::Str(text) => Some(text),
            _ => None,
        }
    }

    pub fn as_object(&self) -> Option<&Object> {
        match self {
            Self::Object(object) => Some(object),
            _ => None,
        }
    }

    pub fn as_array(&self) -> Option<&[Value]> {
        match self {
            Self::Array(values) => Some(values),
            _ => None,
        }
    }

    /// `type(value).__name__` of the Python object `json.loads` returns.
    pub fn type_name(&self) -> &'static str {
        match self {
            Self::Null => "NoneType",
            Self::Bool(_) => "bool",
            Self::Int(_) => "int",
            Self::Float(_) => "float",
            Self::Str(_) | Self::OsText(_) => "str",
            Self::Array(_) => "list",
            Self::Object(_) => "dict",
        }
    }

    /// `bool(value)`.
    pub fn truthy(&self) -> bool {
        match self {
            Self::Null => false,
            Self::Bool(flag) => *flag,
            Self::Int(digits) => digits != "0",
            Self::Float(number) => *number != 0.0,
            Self::Str(text) => !text.is_empty(),
            Self::OsText(_) => true,
            Self::Array(values) => !values.is_empty(),
            Self::Object(object) => !object.is_empty(),
        }
    }

    /// Whether Python can put the value in a set or use it as a key.
    pub fn hashable(&self) -> bool {
        !matches!(self, Self::Array(_) | Self::Object(_))
    }

    /// The exact integer a number equals, if any, as `int` and `float` compare in Python.
    fn integer(&self) -> Option<String> {
        match self {
            Self::Bool(flag) => Some(if *flag { "1" } else { "0" }.to_string()),
            Self::Int(digits) => Some(digits.clone()),
            Self::Float(number) if number.is_finite() && number.fract() == 0.0 => {
                Some(if *number == 0.0 {
                    "0".to_string()
                } else {
                    format!("{number:.0}")
                })
            }
            _ => None,
        }
    }

    /// `left == right` in Python, where `True == 1 == 1.0` and dicts compare without order.
    pub fn py_eq(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Null, Self::Null) => true,
            (Self::Str(left), Self::Str(right)) => left == right,
            (Self::OsText(left), Self::OsText(right)) => left == right,
            (Self::Float(left), Self::Float(right)) => left == right,
            (Self::Array(left), Self::Array(right)) => {
                left.len() == right.len() && left.iter().zip(right).all(|(a, b)| a.py_eq(b))
            }
            (Self::Object(left), Self::Object(right)) => {
                left.len() == right.len()
                    && left.members().all(|(key, value)| {
                        right
                            .get_key(key.os_bytes())
                            .is_some_and(|other| value.py_eq(other))
                    })
            }
            (
                Self::Bool(_) | Self::Int(_) | Self::Float(_),
                Self::Bool(_) | Self::Int(_) | Self::Float(_),
            ) => match (self.integer(), other.integer()) {
                (Some(left), Some(right)) => left == right,
                _ => false,
            },
            _ => false,
        }
    }

    /// `repr(value)` of the Python object `json.loads` returns.
    pub fn py_repr(&self) -> String {
        match self {
            Self::Null => "None".to_string(),
            Self::Bool(true) => "True".to_string(),
            Self::Bool(false) => "False".to_string(),
            Self::Int(digits) => digits.clone(),
            Self::Float(number) => float_repr(*number),
            Self::Str(text) => pytext::repr_str(text),
            Self::OsText(text) => pytext::repr(&text.points()),
            Self::Array(values) => {
                let inner: Vec<String> = values.iter().map(Self::py_repr).collect();
                format!("[{}]", inner.join(", "))
            }
            Self::Object(object) => {
                let inner: Vec<String> = object
                    .members()
                    .map(|(key, value)| format!("{}: {}", key.py_repr(), value.py_repr()))
                    .collect();
                format!("{{{}}}", inner.join(", "))
            }
        }
    }

    /// `str(value)`, as an f-string formats it.
    /// An `OsText` is written as Python writes it to stderr, its surrogates as `\\udcXX`.
    pub fn py_str(&self) -> String {
        match self {
            Self::Str(text) => text.clone(),
            Self::OsText(text) => pytext::stderr_text(text.as_bytes()),
            _ => self.py_repr(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn error(text: &str) -> String {
        loads(text, Duplicates::KeepLast).unwrap_err().to_string()
    }

    #[test]
    fn os_text_reads_undecodable_bytes() {
        let text = r#"{"a\udcff": ["b\udc80\u00e9", "\ud83d\ude00"], "c": 1}"#;
        let value = loads_os_text(text, Duplicates::Refuse).unwrap();
        let Value::Object(object) = &value else {
            panic!("not an object");
        };
        let keys: Vec<&[u8]> = object.members().map(|(key, _)| key.os_bytes()).collect();
        assert_eq!(keys, [&b"a\xff"[..], b"c"]);
        let list = object.get_key(b"a\xff").unwrap().as_array().unwrap();
        assert_eq!(list[0].os_bytes(), Some(&b"b\x80\xc3\xa9"[..]));
        assert!(matches!(&list[1], Value::Str(name) if name == "\u{1f600}"));
        assert_eq!(object.get("c").unwrap().py_repr(), "1");
        assert_eq!(
            value.py_repr(),
            "{'a\\udcff': ['b\\udc80é', '\u{1f600}'], 'c': 1}"
        );
        assert!(value.py_eq(&loads_os_text(text, Duplicates::KeepLast).unwrap()));
        assert_eq!(dumps(&value, &Dumps::default()), text);
        let unsorted =
            loads_os_text(r#"{"\ue000": 1, "\udcff": 2, "z": 3}"#, Duplicates::Refuse).unwrap();
        let sorted = Dumps {
            sort_keys: true,
            ..Dumps::default()
        };
        assert_eq!(
            dumps(&unsorted, &sorted),
            r#"{"z": 3, "\udcff": 2, "\ue000": 1}"#
        );
        assert!(loads(text, Duplicates::KeepLast).is_err());
        assert_eq!(
            loads_os_text(r#"{"\udcff": 1, "\udcff": 2}"#, Duplicates::Refuse)
                .unwrap_err()
                .to_string(),
            "\\udcff is written more than once"
        );
        for (refused, message) in [
            (
                r#""\ud800""#,
                "the string starting at char 0 holds a lone surrogate \\ud800",
            ),
            (
                r#""\udcff\udc7f""#,
                "the string starting at char 0 holds a lone surrogate \\udc7f",
            ),
            (
                r#""\udcc3\udca9""#,
                "the string starting at char 0 escapes bytes os.fsdecode would decode",
            ),
            (
                r#""\udcc3\udca9\udcff""#,
                "the string starting at char 0 escapes bytes os.fsdecode would decode",
            ),
        ] {
            let error = loads_os_text(refused, Duplicates::KeepLast).unwrap_err();
            assert_eq!(error.to_string(), message);
        }
        assert_eq!(
            loads_os_text(r#""\udcc3\u00a9""#, Duplicates::KeepLast)
                .unwrap()
                .os_bytes(),
            Some(&b"\xc3\xc2\xa9"[..])
        );
    }

    #[test]
    #[should_panic(expected = "Object::members")]
    fn string_member_iteration_refuses_os_text_keys() {
        let mut object = Object::default();
        object.insert_key(Key::os_text(b"\xff"), Value::Null);
        let _ = object.iter().count();
    }

    #[test]
    fn decode_errors_match_python() {
        let cases = [
            (
                "{\"a\":1,}",
                "Illegal trailing comma before end of object: line 1 column 7 (char 6)",
            ),
            (
                "[1,]",
                "Illegal trailing comma before end of array: line 1 column 3 (char 2)",
            ),
            (
                "{\"a\" 1}",
                "Expecting ':' delimiter: line 1 column 6 (char 5)",
            ),
            (
                "{1:2}",
                "Expecting property name enclosed in double quotes: line 1 column 2 (char 1)",
            ),
            ("[1 2]", "Expecting ',' delimiter: line 1 column 4 (char 3)"),
            (
                "\"abc",
                "Unterminated string starting at: line 1 column 1 (char 0)",
            ),
            (
                "\"a\u{1}\"",
                "Invalid control character at: line 1 column 3 (char 2)",
            ),
            ("\"\\q\"", "Invalid \\escape: line 1 column 2 (char 1)"),
            (
                "\"\\u12\"",
                "Invalid \\uXXXX escape: line 1 column 3 (char 2)",
            ),
            (
                "\"\\u12x4\"",
                "Invalid \\uXXXX escape: line 1 column 3 (char 2)",
            ),
            ("\"\\u", "Invalid \\uXXXX escape: line 1 column 3 (char 2)"),
            (
                "\"\\u1234",
                "Unterminated string starting at: line 1 column 1 (char 0)",
            ),
            (
                "\"\\",
                "Unterminated string starting at: line 1 column 1 (char 0)",
            ),
            ("1e", "Extra data: line 1 column 2 (char 1)"),
            ("1.", "Extra data: line 1 column 2 (char 1)"),
            ("-01", "Extra data: line 1 column 3 (char 2)"),
            ("-", "Expecting value: line 1 column 1 (char 0)"),
            ("-Inf", "Expecting value: line 1 column 1 (char 0)"),
            ("nul", "Expecting value: line 1 column 1 (char 0)"),
            ("{\"a\":}", "Expecting value: line 1 column 6 (char 5)"),
            ("[", "Expecting value: line 1 column 2 (char 1)"),
            ("[1,", "Expecting value: line 1 column 4 (char 3)"),
            ("[1,2", "Expecting ',' delimiter: line 1 column 5 (char 4)"),
            (
                "{",
                "Expecting property name enclosed in double quotes: line 1 column 2 (char 1)",
            ),
            (
                "{\"a\":1,",
                "Expecting property name enclosed in double quotes: line 1 column 8 (char 7)",
            ),
            (
                "{\"a\"",
                "Expecting ':' delimiter: line 1 column 5 (char 4)",
            ),
            (
                "\u{feff}{}",
                "Unexpected UTF-8 BOM (decode using utf-8-sig): line 1 column 1 (char 0)",
            ),
            (" ", "Expecting value: line 1 column 2 (char 1)"),
            (
                "{\"a\":1 \"b\":2}",
                "Expecting ',' delimiter: line 1 column 8 (char 7)",
            ),
            (
                "{\"é\": [1]\n \"b\": 2}",
                "Expecting ',' delimiter: line 2 column 2 (char 11)",
            ),
        ];
        for (text, message) in cases {
            assert_eq!(error(text), message, "{text:?}");
        }
        assert!(
            error(&format!("1{}", "0".repeat(4300))).starts_with("Exceeds the limit (4300 digits)")
        );
        assert!(loads(&format!("-{}", "9".repeat(4300)), Duplicates::KeepLast).is_ok());
    }

    #[test]
    fn values_keep_python_semantics() {
        let value = loads(
            "{\"b\": 1, \"a\": [NaN, -Infinity, 1E+2, -0, 9007199254740993, \"\\ud83d\\ude00\"], \"b\": 2}",
            Duplicates::KeepLast,
        )
        .unwrap();
        let object = value.as_object().unwrap();
        assert_eq!(
            object
                .iter()
                .map(|(key, _)| key.as_str())
                .collect::<Vec<_>>(),
            ["b", "a"]
        );
        assert!(object.get("b").unwrap().py_eq(&Value::Int("2".into())));
        assert_eq!(
            object.get("a").unwrap().py_repr(),
            "[nan, -inf, 100.0, 0, 9007199254740993, '\u{1f600}']"
        );
        assert_eq!(
            loads(
                "{\"b\": {\"x\": 1, \"x\": 2, \"a\": 0, \"a\": 1}}",
                Duplicates::Refuse
            )
            .unwrap_err(),
            ParseError::Duplicates(vec!["a".into(), "x".into()])
        );
        assert!(matches!(
            loads("\"\\ud800\"", Duplicates::KeepLast),
            Err(ParseError::Value(_))
        ));
        // Unoptimized frames are large; a release build runs on the 8 MiB main-thread stack.
        let deep = std::thread::Builder::new()
            .stack_size(64 << 20)
            .spawn(|| {
                let nested = format!("{}{}", "[".repeat(MAX_DEPTH), "]".repeat(MAX_DEPTH));
                let refused = loads(&"[".repeat(MAX_DEPTH + 1), Duplicates::KeepLast);
                (
                    loads(&nested, Duplicates::KeepLast).is_ok(),
                    matches!(refused, Err(ParseError::Value(_))),
                )
            })
            .unwrap()
            .join()
            .unwrap();
        assert_eq!(deep, (true, true));
    }

    #[test]
    fn equality_follows_python() {
        let one = Value::Int("1".into());
        assert!(one.py_eq(&Value::Bool(true)));
        assert!(one.py_eq(&Value::Float(1.0)));
        assert!(Value::Int("0".into()).py_eq(&Value::Float(-0.0)));
        assert!(!Value::Int("9007199254740993".into()).py_eq(&Value::Float(9007199254740992.0)));
        assert!(!one.py_eq(&Value::Str("1".into())));
        let left = loads("{\"a\": 1, \"b\": [true]}", Duplicates::KeepLast).unwrap();
        let right = loads("{\"b\": [1.0], \"a\": 1}", Duplicates::KeepLast).unwrap();
        assert!(left.py_eq(&right));
    }

    #[test]
    fn float_repr_matches_python() {
        let cases = [
            (0.0, "0.0"),
            (-0.0, "-0.0"),
            (1.5, "1.5"),
            (100.0, "100.0"),
            (1e16, "1e+16"),
            (1.5e16, "1.5e+16"),
            (1e15, "1000000000000000.0"),
            (123456789012345680.0, "1.2345678901234568e+17"),
            (0.0001, "0.0001"),
            (0.00001, "1e-05"),
            (1.5e-7, "1.5e-07"),
            (4e-5, "4e-05"),
            (1e100, "1e+100"),
            (0.1 + 0.2, "0.30000000000000004"),
            (5e-324, "5e-324"),
            (1.7976931348623157e308, "1.7976931348623157e+308"),
            (0.001045, "0.001045"),
            (f64::from_bits(0xc3139c02f39d9a3d), "-1379890262140559.2"),
            (f64::from_bits(0x4318b888cc0e795d), "1739574279904855.2"),
        ];
        for (value, expected) in cases {
            assert_eq!(float_repr(value), expected);
        }
    }

    #[test]
    fn os_text_is_written_as_python_writes_surrogateescape_text() {
        let value = Value::Array(vec![
            Value::os_text(b"a\xffb\xc3\xa9\xee\x80\x80"),
            Value::os_text(b"x"),
        ]);
        assert!(matches!(&value.as_array().unwrap()[1], Value::Str(text) if text == "x"));
        let options = Dumps {
            indent: Some(2),
            ..Dumps::default()
        };
        assert_eq!(
            dumps(&value, &options),
            "[\n  \"a\\udcffb\\u00e9\\ue000\",\n  \"x\"\n]"
        );
        let text = Value::os_text(b"a\xffb\xc3\xa9");
        assert_eq!(text.py_repr(), "'a\\udcffbé'");
        assert_eq!(text.type_name(), "str");
        assert!(text.py_eq(&Value::os_text(b"a\xffb\xc3\xa9")));
        assert!(!text.py_eq(&Value::Str("a\u{fffd}b\u{e9}".to_string())));
    }

    #[test]
    fn dumps_matches_python() {
        let value = loads(
            "{\"z\": [1, 2.5, null, true], \"a\": {\"q\\\"\\\\\": \"\\u00e9\\u96ea\\ud83d\\ude00\\u007f\\u0001\\n\"}, \"e\": [], \"o\": {}}",
            Duplicates::KeepLast,
        )
        .unwrap();
        assert_eq!(
            dumps(&value, &Dumps::default()),
            "{\"z\": [1, 2.5, null, true], \"a\": {\"q\\\"\\\\\": \"\\u00e9\\u96ea\\ud83d\\ude00\\u007f\\u0001\\n\"}, \"e\": [], \"o\": {}}"
        );
        assert_eq!(
            dumps(
                &value,
                &Dumps {
                    indent: Some(2),
                    sort_keys: true,
                    ensure_ascii: false,
                    ..Dumps::default()
                }
            ),
            "{\n  \"a\": {\n    \"q\\\"\\\\\": \"é雪\u{1f600}\u{7f}\\u0001\\n\"\n  },\n  \"e\": [],\n  \"o\": {},\n  \"z\": [\n    1,\n    2.5,\n    null,\n    true\n  ]\n}"
        );
        assert_eq!(
            dumps(
                &value,
                &Dumps {
                    indent: Some(0),
                    ..Dumps::default()
                }
            ),
            "{\n\"z\": [\n1,\n2.5,\nnull,\ntrue\n],\n\"a\": {\n\"q\\\"\\\\\": \"\\u00e9\\u96ea\\ud83d\\ude00\\u007f\\u0001\\n\"\n},\n\"e\": [],\n\"o\": {}\n}"
        );
        let compact = Dumps {
            separators: Some((",".into(), ":".into())),
            ..Dumps::default()
        };
        let numbers = loads(
            "[NaN, Infinity, -Infinity, 1e16, -0.0, 12345678901234567890]",
            Duplicates::KeepLast,
        )
        .unwrap();
        assert_eq!(
            dumps(&numbers, &compact),
            "[NaN,Infinity,-Infinity,1e+16,-0.0,12345678901234567890]"
        );
    }

    #[test]
    fn each_escaped_character_is_escaped_in_plain_text_too() {
        let ascii = Dumps::default();
        let unicode = Dumps {
            ensure_ascii: false,
            ..Dumps::default()
        };
        for (text, escaped, kept) in [
            ("a b~", "a b~", "a b~"),
            ("a\\b", "a\\\\b", "a\\\\b"),
            ("a\"b", "a\\\"b", "a\\\"b"),
            ("a\u{1f}b", "a\\u001fb", "a\\u001fb"),
            ("a\u{7f}b", "a\\u007fb", "a\u{7f}b"),
            ("a\u{e9}b", "a\\u00e9b", "a\u{e9}b"),
        ] {
            let value = Value::Str(text.into());
            assert_eq!(dumps(&value, &ascii), format!("\"{escaped}\""));
            assert_eq!(dumps(&value, &unicode), format!("\"{kept}\""));
        }
    }

    #[test]
    fn objects_keep_their_keys_past_the_indexed_size() {
        let mut object = Object::default();
        for at in 0..2 * SCANNED {
            object.insert(format!("k{at}"), Value::Int(at.to_string()));
            object.insert("k0".into(), Value::Int(at.to_string()));
            assert_eq!(object.len(), at + 1);
        }
        let names: Vec<&String> = object.iter().map(|(name, _)| name).collect();
        for (at, name) in names.into_iter().enumerate() {
            assert_eq!(*name, format!("k{at}"));
            let expected = if at == 0 { 2 * SCANNED - 1 } else { at };
            assert_eq!(object.get(name).unwrap().py_str(), expected.to_string());
        }
        assert!(object.get("k").is_none());
        object
            .get_mut("k20")
            .map(|value| *value = Value::Null)
            .unwrap();
        assert!(matches!(object.get("k20"), Some(Value::Null)));
    }
}
