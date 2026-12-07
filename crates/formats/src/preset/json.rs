//! Minimal JSON reader for the preset header (validation plus one top-level string member)
//! and the writer for the import report.

use alloc::string::String;

const MAX_DEPTH: usize = 64;

/// A top-level member of a JSON object: absent / null, a string, or another value's source text.
#[derive(Debug, PartialEq, Eq)]
pub enum Member {
    Missing,
    Str(String),
    Other(String),
}

/// Validates `text` as a JSON object and returns its member `key`. `Err` when it is not an object.
pub fn object_member(text: &str, key: &str) -> Result<Member, ()> {
    let b = text.as_bytes();
    let mut p = Parser { b, i: 0 };
    p.ws();
    if p.peek() != Some(b'{') {
        return Err(());
    }
    let mut found = Member::Missing;
    p.i += 1;
    p.ws();
    if p.peek() == Some(b'}') {
        p.i += 1;
    } else {
        loop {
            p.ws();
            let k = p.string()?;
            p.ws();
            p.expect(b':')?;
            p.ws();
            let start = p.i;
            let is_str = p.peek() == Some(b'"');
            let v = if is_str { Some(p.string()?) } else { None };
            if !is_str {
                p.value(1)?;
            }
            if k == key {
                found = match v {
                    Some(s) => Member::Str(s),
                    None if &b[start..p.i] == b"null" => Member::Missing,
                    None => Member::Other(String::from(&text[start..p.i])),
                };
            }
            p.ws();
            match p.next() {
                Some(b',') => continue,
                Some(b'}') => break,
                _ => return Err(()),
            }
        }
    }
    p.ws();
    if p.i != b.len() {
        return Err(());
    }
    Ok(found)
}

struct Parser<'a> {
    b: &'a [u8],
    i: usize,
}

impl Parser<'_> {
    fn peek(&self) -> Option<u8> {
        self.b.get(self.i).copied()
    }

    fn next(&mut self) -> Option<u8> {
        let c = self.peek();
        self.i += 1;
        c
    }

    fn expect(&mut self, c: u8) -> Result<(), ()> {
        if self.next() == Some(c) {
            Ok(())
        } else {
            Err(())
        }
    }

    fn ws(&mut self) {
        while matches!(self.peek(), Some(b' ' | b'\t' | b'\n' | b'\r')) {
            self.i += 1;
        }
    }

    fn lit(&mut self, s: &[u8]) -> Result<(), ()> {
        if self.b.get(self.i..self.i + s.len()) == Some(s) {
            self.i += s.len();
            Ok(())
        } else {
            Err(())
        }
    }

    fn value(&mut self, depth: usize) -> Result<(), ()> {
        if depth > MAX_DEPTH {
            return Err(());
        }
        match self.peek().ok_or(())? {
            b'{' => self.container(b'}', depth, true),
            b'[' => self.container(b']', depth, false),
            b'"' => self.string().map(|_| ()),
            b't' => self.lit(b"true"),
            b'f' => self.lit(b"false"),
            b'n' => self.lit(b"null"),
            _ => self.number(),
        }
    }

    fn container(&mut self, close: u8, depth: usize, keyed: bool) -> Result<(), ()> {
        self.i += 1;
        self.ws();
        if self.peek() == Some(close) {
            self.i += 1;
            return Ok(());
        }
        loop {
            self.ws();
            if keyed {
                self.string()?;
                self.ws();
                self.expect(b':')?;
                self.ws();
            }
            self.value(depth + 1)?;
            self.ws();
            match self.next() {
                Some(b',') => continue,
                Some(c) if c == close => return Ok(()),
                _ => return Err(()),
            }
        }
    }

    fn number(&mut self) -> Result<(), ()> {
        let start = self.i;
        if self.peek() == Some(b'-') {
            self.i += 1;
        }
        let digits = |p: &mut Self| {
            let s = p.i;
            while matches!(p.peek(), Some(b'0'..=b'9')) {
                p.i += 1;
            }
            p.i > s
        };
        if self.peek() == Some(b'0') {
            self.i += 1;
        } else if !digits(self) {
            return Err(());
        }
        if self.peek() == Some(b'.') {
            self.i += 1;
            if !digits(self) {
                return Err(());
            }
        }
        if matches!(self.peek(), Some(b'e' | b'E')) {
            self.i += 1;
            if matches!(self.peek(), Some(b'+' | b'-')) {
                self.i += 1;
            }
            if !digits(self) {
                return Err(());
            }
        }
        if self.i == start {
            Err(())
        } else {
            Ok(())
        }
    }

    fn hex4(&mut self) -> Result<u32, ()> {
        let s = self.b.get(self.i..self.i + 4).ok_or(())?;
        let s = core::str::from_utf8(s).map_err(|_| ())?;
        let v = u32::from_str_radix(s, 16).map_err(|_| ())?;
        self.i += 4;
        Ok(v)
    }

    fn string(&mut self) -> Result<String, ()> {
        self.expect(b'"')?;
        let mut out = String::new();
        loop {
            let start = self.i;
            while !matches!(self.peek(), Some(b'"' | b'\\') | None) {
                if self.b[self.i] < 0x20 {
                    return Err(());
                }
                self.i += 1;
            }
            out.push_str(core::str::from_utf8(&self.b[start..self.i]).map_err(|_| ())?);
            match self.next().ok_or(())? {
                b'"' => return Ok(out),
                _ => {
                    let c = match self.next().ok_or(())? {
                        b'"' => '"',
                        b'\\' => '\\',
                        b'/' => '/',
                        b'b' => '\u{8}',
                        b'f' => '\u{c}',
                        b'n' => '\n',
                        b'r' => '\r',
                        b't' => '\t',
                        b'u' => self.unicode()?,
                        _ => return Err(()),
                    };
                    out.push(c);
                }
            }
        }
    }

    fn unicode(&mut self) -> Result<char, ()> {
        let hi = self.hex4()?;
        if (0xd800..0xdc00).contains(&hi) && self.b.get(self.i..self.i + 2) == Some(b"\\u") {
            let save = self.i;
            self.i += 2;
            let lo = self.hex4()?;
            if (0xdc00..0xe000).contains(&lo) {
                return Ok(char::from_u32(0x10000 + ((hi - 0xd800) << 10) + (lo - 0xdc00)).unwrap_or('\u{fffd}'));
            }
            self.i = save;
        }
        Ok(char::from_u32(hi).unwrap_or('\u{fffd}'))
    }
}

/// Appends `s` as a JSON string literal.
pub fn push_str(out: &mut String, s: &str) {
    use core::fmt::Write;
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            c if (c as u32) < 0x20 => {
                let _ = write!(out, "\\u{:04x}", c as u32);
            }
            c => out.push(c),
        }
    }
    out.push('"');
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_one_member_of_a_valid_object() {
        let t = r#" {"a": [1, {"b": null}], "fileType": "SerumPreset", "n": -1.5e3} "#;
        assert_eq!(object_member(t, "fileType"), Ok(Member::Str("SerumPreset".into())));
        assert_eq!(object_member(t, "n"), Ok(Member::Other("-1.5e3".into())));
        assert_eq!(object_member(t, "zz"), Ok(Member::Missing));
        assert_eq!(object_member(r#"{"fileType": null}"#, "fileType"), Ok(Member::Missing));
        assert_eq!(object_member("{}", "x"), Ok(Member::Missing));
    }

    #[test]
    fn rejects_invalid_json_and_non_objects() {
        for t in [
            "",
            "[]",
            "{",
            r#"{"a":}"#,
            r#"{"a":1,}"#,
            r#"{"a":01}"#,
            "{} x",
            r#"{"a":tru}"#,
            "\"s\"",
        ] {
            assert_eq!(object_member(t, "a"), Err(()), "{t}");
        }
        let deep = alloc::format!("{{\"a\":{}{}}}", "[".repeat(100), "]".repeat(100));
        assert_eq!(object_member(&deep, "a"), Err(()));
    }

    #[test]
    fn writes_escaped_strings() {
        let mut s = String::new();
        push_str(&mut s, "a\"b\\c\n\u{1}");
        assert_eq!(s, "\"a\\\"b\\\\c\\n\\u0001\"");
    }
}
