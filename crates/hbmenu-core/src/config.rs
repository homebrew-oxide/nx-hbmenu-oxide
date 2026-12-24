// SPDX-License-Identifier: ISC
// Copyright 2017-2018 nx-hbmenu Authors

//! The configuration files of the menu, in the format of libconfig.

use alloc::string::String;
use alloc::vec::Vec;
use core::fmt::Write;

/// How deep groups and lists can nest, so that a file cannot use up the stack.
const MAX_DEPTH: usize = 64;

#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    Bool(bool),
    Int { value: i32, hex: bool },
    Int64 { value: i64, hex: bool },
    Float(f64),
    String(String),
    Array(Vec<Value>),
    List(Vec<Value>),
    Group(Group),
}

/// The settings of a group, in the order of the file.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Group(pub Vec<(String, Value)>);

impl Group {
    pub fn get(&self, name: &str) -> Option<&Value> {
        self.0.iter().find(|(key, _)| key == name).map(|(_, v)| v)
    }

    pub fn get_mut(&mut self, name: &str) -> Option<&mut Value> {
        self.0
            .iter_mut()
            .find(|(key, _)| key == name)
            .map(|(_, v)| v)
    }

    pub fn str(&self, name: &str) -> Option<&str> {
        self.get(name)?.as_str()
    }
}

impl Value {
    pub fn as_str(&self) -> Option<&str> {
        match self {
            Self::String(text) => Some(text),
            _ => None,
        }
    }

    pub fn as_bool(&self) -> Option<bool> {
        match self {
            Self::Bool(value) => Some(*value),
            _ => None,
        }
    }

    /// An integer that fits in 32 bits.
    pub fn as_int(&self) -> Option<i32> {
        match *self {
            Self::Int { value, .. } => Some(value),
            Self::Int64 { value, .. } => value.try_into().ok(),
            _ => None,
        }
    }

    pub fn as_group(&self) -> Option<&Group> {
        match self {
            Self::Group(group) => Some(group),
            _ => None,
        }
    }

    pub fn len(&self) -> usize {
        match self {
            Self::Array(items) | Self::List(items) => items.len(),
            Self::Group(group) => group.0.len(),
            _ => 0,
        }
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    pub fn element(&self, index: usize) -> Option<&Value> {
        match self {
            Self::Array(items) | Self::List(items) => items.get(index),
            Self::Group(group) => group.0.get(index).map(|(_, value)| value),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Error;

/// Reads a file for `@include`.
pub type Include<'a> = dyn Fn(&str) -> Option<String> + 'a;

struct Parser<'a> {
    rest: &'a [u8],
    include: &'a Include<'a>,
    includes: usize,
}

/// Parses a whole file.
pub fn parse(text: &str, include: &Include<'_>) -> Result<Group, Error> {
    let mut parser = Parser {
        rest: text.as_bytes(),
        include,
        includes: 0,
    };
    let mut root = Group::default();
    parser.settings(&mut root, 0)?;
    parser.skip();
    if parser.rest.is_empty() {
        Ok(root)
    } else {
        Err(Error)
    }
}

fn is_name_start(byte: u8) -> bool {
    byte.is_ascii_alphabetic() || byte == b'*'
}

fn is_name(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'*')
}

impl Parser<'_> {
    fn skip(&mut self) {
        loop {
            let spaces = self.rest.iter().take_while(|b| b.is_ascii_whitespace());
            self.rest = &self.rest[spaces.count()..];
            if self.rest.starts_with(b"#") || self.rest.starts_with(b"//") {
                let line = self.rest.iter().position(|&b| b == b'\n');
                self.rest = &self.rest[line.unwrap_or(self.rest.len())..];
            } else if self.rest.starts_with(b"/*") {
                let end = self.rest[2..].windows(2).position(|w| w == b"*/");
                self.rest = &self.rest[end.map_or(self.rest.len(), |at| at + 4)..];
            } else {
                return;
            }
        }
    }

    fn eat(&mut self, byte: u8) -> bool {
        self.skip();
        let found = self.rest.first() == Some(&byte);
        if found {
            self.rest = &self.rest[1..];
        }
        found
    }

    fn take_while(&mut self, wanted: impl Fn(u8) -> bool) -> &[u8] {
        let length = self.rest.iter().take_while(|&&b| wanted(b)).count();
        let (taken, rest) = self.rest.split_at(length);
        self.rest = rest;
        taken
    }

    /// Adds settings to the group as long as a name or an include follows.
    fn settings(&mut self, group: &mut Group, depth: usize) -> Result<(), Error> {
        loop {
            self.skip();
            if self.rest.starts_with(b"@include") {
                self.rest = &self.rest[8..];
                self.skip();
                let path = self.string()?;
                self.includes += 1;
                if self.includes > 10 {
                    return Err(Error);
                }
                let text = (self.include)(&path).ok_or(Error)?;
                let mut included = Parser {
                    rest: text.as_bytes(),
                    include: self.include,
                    includes: self.includes,
                };
                included.settings(group, depth)?;
                included.skip();
                if !included.rest.is_empty() {
                    return Err(Error);
                }
                continue;
            }
            if !self.rest.first().is_some_and(|&b| is_name_start(b)) {
                return Ok(());
            }
            let name = self.take_while(is_name);
            let name = String::from_utf8_lossy(name).into_owned();
            if !self.eat(b'=') && !self.eat(b':') {
                return Err(Error);
            }
            let value = self.value(depth)?;
            if group.get(&name).is_some() {
                return Err(Error);
            }
            group.0.push((name, value));
            if !self.eat(b';') {
                self.eat(b',');
            }
        }
    }

    fn value(&mut self, depth: usize) -> Result<Value, Error> {
        if depth >= MAX_DEPTH {
            return Err(Error);
        }
        if self.eat(b'{') {
            let mut group = Group::default();
            self.settings(&mut group, depth + 1)?;
            return if self.eat(b'}') {
                Ok(Value::Group(group))
            } else {
                Err(Error)
            };
        }
        if self.eat(b'(') {
            return Ok(Value::List(self.elements(b')', depth + 1)?));
        }
        if self.eat(b'[') {
            let items = self.elements(b']', depth + 1)?;
            let same_type = items
                .windows(2)
                .all(|pair| core::mem::discriminant(&pair[0]) == core::mem::discriminant(&pair[1]));
            let scalars = !items
                .iter()
                .any(|v| matches!(v, Value::Array(_) | Value::List(_) | Value::Group(_)));
            return if same_type && scalars {
                Ok(Value::Array(items))
            } else {
                Err(Error)
            };
        }
        self.skip();
        match self.rest.first() {
            Some(b'"') => {
                let mut text = self.string()?;
                loop {
                    self.skip();
                    if self.rest.first() != Some(&b'"') {
                        return Ok(Value::String(text));
                    }
                    text.push_str(&self.string()?);
                }
            }
            Some(&b) if b.is_ascii_alphabetic() => {
                let word = self.take_while(is_name);
                if word.eq_ignore_ascii_case(b"true") {
                    Ok(Value::Bool(true))
                } else if word.eq_ignore_ascii_case(b"false") {
                    Ok(Value::Bool(false))
                } else {
                    Err(Error)
                }
            }
            _ => self.number(),
        }
    }

    fn elements(&mut self, end: u8, depth: usize) -> Result<Vec<Value>, Error> {
        let mut items = Vec::new();
        loop {
            if self.eat(end) {
                return Ok(items);
            }
            items.push(self.value(depth)?);
            if !self.eat(b',') {
                return if self.eat(end) { Ok(items) } else { Err(Error) };
            }
        }
    }

    fn string(&mut self) -> Result<String, Error> {
        if self.rest.first() != Some(&b'"') {
            return Err(Error);
        }
        let mut bytes = Vec::new();
        let mut at = 1;
        loop {
            let byte = *self.rest.get(at).ok_or(Error)?;
            at += 1;
            match byte {
                b'"' => break,
                b'\\' => {
                    let escape = *self.rest.get(at).ok_or(Error)?;
                    at += 1;
                    match escape {
                        b'n' => bytes.push(b'\n'),
                        b'r' => bytes.push(b'\r'),
                        b't' => bytes.push(b'\t'),
                        b'f' => bytes.push(0x0c),
                        b'\\' | b'"' => bytes.push(escape),
                        b'x' => {
                            let digits = self.rest.get(at..at + 2);
                            let value = digits
                                .and_then(|d| core::str::from_utf8(d).ok())
                                .and_then(|d| u8::from_str_radix(d, 16).ok());
                            match value {
                                Some(value) => {
                                    bytes.push(value);
                                    at += 2;
                                }
                                None => bytes.extend_from_slice(b"\\x"),
                            }
                        }
                        _ => bytes.extend_from_slice(&[b'\\', escape]),
                    }
                }
                _ => bytes.push(byte),
            }
        }
        self.rest = &self.rest[at..];
        Ok(String::from_utf8_lossy(&bytes).into_owned())
    }

    fn number(&mut self) -> Result<Value, Error> {
        let token =
            self.take_while(|b| b.is_ascii_alphanumeric() || matches!(b, b'+' | b'-' | b'.'));
        let token = core::str::from_utf8(token).map_err(|_| Error)?;
        let (body, long) = match token.strip_suffix("LL").or_else(|| token.strip_suffix('L')) {
            Some(body) => (body, true),
            None => (token, false),
        };
        let radix = [
            ("0x", 16),
            ("0X", 16),
            ("0b", 2),
            ("0B", 2),
            ("0o", 8),
            ("0q", 8),
        ]
        .into_iter()
        .find_map(|(prefix, radix)| Some((body.strip_prefix(prefix)?, radix)));
        if let Some((digits, radix)) = radix {
            let value = u64::from_str_radix(digits, radix).map_err(|_| Error)?;
            let hex = radix == 16;
            return Ok(match u32::try_from(value) {
                Ok(value) if !long => Value::Int {
                    value: value.cast_signed(),
                    hex,
                },
                _ => Value::Int64 {
                    value: value.cast_signed(),
                    hex,
                },
            });
        }
        let digits = body.strip_prefix(['+', '-']).unwrap_or(body);
        if !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit()) {
            let value: i64 = body.parse().map_err(|_| Error)?;
            return Ok(match i32::try_from(value) {
                Ok(value) if !long => Value::Int { value, hex: false },
                _ => Value::Int64 { value, hex: false },
            });
        }
        let is_float = !long
            && body.contains(['.', 'e', 'E'])
            && body
                .bytes()
                .all(|b| b.is_ascii_digit() || b"+-.eE".contains(&b));
        match body.parse() {
            Ok(value) if is_float => Ok(Value::Float(value)),
            _ => Err(Error),
        }
    }
}

/// Writes a file as libconfig does.
pub fn write(root: &Group) -> String {
    let mut out = String::new();
    for (name, value) in &root.0 {
        write_setting(&mut out, name, value, 0);
    }
    out
}

fn indent(out: &mut String, depth: usize) {
    for _ in 0..depth {
        out.push_str("  ");
    }
}

fn write_setting(out: &mut String, name: &str, value: &Value, depth: usize) {
    indent(out, depth);
    out.push_str(name);
    out.push_str(if matches!(value, Value::Group(_)) {
        " : "
    } else {
        " = "
    });
    write_value(out, value, depth);
    out.push_str(";\n");
}

fn write_value(out: &mut String, value: &Value, depth: usize) {
    match value {
        Value::Bool(value) => out.push_str(if *value { "true" } else { "false" }),
        Value::Int { value, hex: true } => {
            let _ = write!(out, "0x{:X}", value.cast_unsigned());
        }
        Value::Int { value, .. } => {
            let _ = write!(out, "{value}");
        }
        Value::Int64 { value, hex: true } => {
            let _ = write!(out, "0x{:X}L", value.cast_unsigned());
        }
        Value::Int64 { value, .. } => {
            let _ = write!(out, "{value}L");
        }
        Value::Float(value) => {
            // Six decimals without the zeros at the end, but never without one after the point.
            let text = alloc::format!("{value:.6}");
            let text = text.trim_end_matches('0');
            out.push_str(text);
            if text.ends_with('.') {
                out.push('0');
            }
        }
        Value::String(text) => {
            out.push('"');
            for c in text.chars() {
                match c {
                    '"' | '\\' => out.extend(['\\', c]),
                    '\n' => out.push_str("\\n"),
                    '\r' => out.push_str("\\r"),
                    '\t' => out.push_str("\\t"),
                    '\x0c' => out.push_str("\\f"),
                    c if c < ' ' => {
                        let _ = write!(out, "\\x{:02X}", u32::from(c));
                    }
                    c => out.push(c),
                }
            }
            out.push('"');
        }
        Value::Array(items) | Value::List(items) => {
            let (open, close) = if matches!(value, Value::Array(_)) {
                ('[', ']')
            } else {
                ('(', ')')
            };
            out.push(open);
            out.push(' ');
            for (index, item) in items.iter().enumerate() {
                write_value(out, item, depth + 1);
                if index + 1 < items.len() {
                    out.push(',');
                }
                out.push(' ');
            }
            out.push(close);
        }
        Value::Group(group) => {
            out.push('\n');
            indent(out, depth);
            out.push_str("{\n");
            for (name, value) in &group.0 {
                write_setting(out, name, value, depth + 1);
            }
            indent(out, depth);
            out.push('}');
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writes_as_libconfig_does() {
        let text = r#"# a comment
themePath = "old.cfg"; /* more */
other: { flag = true; no = FALSE; n = 42; neg = -7; big = 123456789012L; hex = 0x1F; hexbig = 0x100000000L;
  f = 1.5; e = 2.5e10; small = 1e-7; whole = 3.0; s = "a \"q\" \\ \t \n \x41 \xc3\xa4 ü" " joined";
  arr = [1, 2, 3]; empty = []; list = (1, "two", { three = 3; }, [4.0]); none = (); g = { }; };
last: "x";
"#;
        let expected = concat!(
            "themePath = \"old.cfg\";\n",
            "other : \n",
            "{\n",
            "  flag = true;\n",
            "  no = false;\n",
            "  n = 42;\n",
            "  neg = -7;\n",
            "  big = 123456789012L;\n",
            "  hex = 0x1F;\n",
            "  hexbig = 0x100000000L;\n",
            "  f = 1.5;\n",
            "  e = 25000000000.0;\n",
            "  small = 0.0;\n",
            "  whole = 3.0;\n",
            "  s = \"a \\\"q\\\" \\\\ \\t \\n A ä ü joined\";\n",
            "  arr = [ 1, 2, 3 ];\n",
            "  empty = [ ];\n",
            "  list = ( 1, \"two\", \n",
            "    {\n",
            "      three = 3;\n",
            "    }, [ 4.0 ] );\n",
            "  none = ( );\n",
            "  g : \n",
            "  {\n",
            "  };\n",
            "};\n",
            "last = \"x\";\n",
        );
        assert_eq!(write(&parse(text, &|_| None).unwrap()), expected);
    }
}
