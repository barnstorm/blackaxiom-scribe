//! Where the parts of the project document are in `project.json`: a diagnostic names its field by path
//! (`graphs/<id>/nodes/<id>/policy`) and this gives the line and column of that field in the source (SCRIBE 18:
//! "source URI, source range"; AUT-006: "Validation shall identify the definition and source location of each
//! diagnostic").
//!
//! The index is made from the text of the file itself when the document is the file's content (the studio saves on
//! every edit, so it is), else from the document as SCRIBE writes it (`workspace::pretty`): the ranges then are
//! those of the file as it would be saved. Lines and columns count from 1; a column counts characters.

use nexus::Value;
use std::collections::BTreeMap;

/// A place in a source file: from `(start_line, start_column)` up to `(end_line, end_column)`, the end exclusive.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Range {
    pub start_line: i64,
    pub start_column: i64,
    pub end_line: i64,
    pub end_column: i64,
}

impl Range {
    pub fn to_value(&self) -> Value {
        Value::map([
            ("start_line", self.start_line.into()),
            ("start_column", self.start_column.into()),
            ("end_line", self.end_line.into()),
            ("end_column", self.end_column.into()),
        ])
    }
}

/// A member of an object or an element of an array: the range of its value, and of its key when it has one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Span {
    pub key: Option<Range>,
    pub value: Range,
}

impl Span {
    /// From the start of the key, when there is one, to the end of the value: what a person reading the file sees
    /// as the field.
    pub fn whole(&self) -> Range {
        match self.key {
            Some(k) => Range { start_line: k.start_line, start_column: k.start_column, end_line: self.value.end_line, end_column: self.value.end_column },
            None => self.value,
        }
    }
}

/// The spans of a JSON text by pointer (`/graphs/0/nodes/1/policy`).
#[derive(Clone, Debug, Default)]
pub struct Index {
    /// What the text is: `project.json`, the project's one source document.
    pub uri: String,
    spans: BTreeMap<String, Span>,
}

impl Index {
    /// Indexes a JSON text. Fails, saying where, when the text is not JSON (the document was parsed before it comes
    /// here, so it does not fail for a document SCRIBE loaded).
    pub fn parse(uri: &str, text: &str) -> Result<Index, String> {
        let mut s = Scanner { bytes: text.as_bytes(), pos: 0, line: 1, column: 1 };
        let mut spans = BTreeMap::new();
        s.skip_ws();
        let (start_line, start_column) = (s.line, s.column);
        s.value(&mut String::new(), &mut spans)?;
        s.skip_ws();
        if s.pos != s.bytes.len() {
            return Err(format!("{}:{}:{}: text after the document", uri, s.line, s.column));
        }
        spans.insert(String::new(), Span { key: None, value: Range { start_line, start_column, end_line: s.line, end_column: s.column } });
        Ok(Index { uri: uri.to_string(), spans })
    }

    /// The index of a document as SCRIBE writes it.
    pub fn of_document(uri: &str, doc: &Value) -> Index {
        Index::parse(uri, &crate::workspace::pretty(doc)).expect("a document that serialises is JSON")
    }

    /// The index of the project's file when the file holds this document, else of the document as it would be saved.
    pub fn of_project(dir: Option<&std::path::Path>, doc: &Value) -> Index {
        const URI: &str = crate::workspace::PROJECT_FILE;
        if let Some(text) = dir.and_then(|d| std::fs::read_to_string(d.join(URI)).ok()) {
            if let Ok(file) = nexus::json::parse(&text) {
                if &file == doc {
                    if let Ok(index) = Index::parse(URI, &text) {
                        return index;
                    }
                }
            }
        }
        Index::of_document(URI, doc)
    }

    pub fn get(&self, pointer: &str) -> Option<&Span> {
        self.spans.get(pointer)
    }

    /// The span of what a diagnostic's path names. A path is `section/<id>/<field>...`: each segment is a key of an
    /// object, or the identifier of an entry of a list (its `id`, else its `key`, else the entry itself when it is a
    /// name), or `#<n>` for the entry at that place. A path that stops short of a value (a missing field, a list
    /// the entry is not in) gives the nearest part of it the document has, so the author is taken to the definition.
    pub fn locate<'a>(&'a self, doc: &'a Value, path: &str) -> Option<&'a Span> {
        let mut current = doc;
        let mut pointer = String::new();
        let mut found = self.spans.get("");
        let segments: Vec<&str> = path.split('/').filter(|s| !s.is_empty()).collect();
        for (i, segment) in segments.iter().enumerate() {
            let next = match current {
                Value::Map(m) => {
                    pointer.push('/');
                    pointer.push_str(segment);
                    m.get(*segment)
                }
                Value::List(l) => {
                    let place = if let Some(n) = segment.strip_prefix('#').and_then(|n| n.parse::<usize>().ok()) {
                        Some(n)
                    } else {
                        l.iter().position(|e| match e {
                            Value::Str(s) => s == *segment,
                            other => crate::workspace::text(other, "id") == *segment || crate::workspace::text(other, "key") == *segment,
                        })
                    };
                    match place.filter(|n| *n < l.len()) {
                        Some(n) => {
                            pointer.push('/');
                            pointer.push_str(&n.to_string());
                            Some(&l[n])
                        }
                        None => None,
                    }
                }
                _ => None,
            };
            match next {
                Some(child) => {
                    current = child;
                    if let Some(span) = self.spans.get(&pointer) {
                        found = Some(span);
                    }
                }
                None => {
                    // The path goes on past what the document has: the last part found, or for a key of an object
                    // the key's own span when the index has it (a field the compiler reports is missing).
                    if matches!(current, Value::Map(_)) {
                        pointer.push('/');
                        pointer.push_str(segment);
                        if let Some(span) = self.spans.get(&pointer) {
                            found = Some(span);
                        }
                    }
                    let _ = i;
                    break;
                }
            }
        }
        found
    }
}

struct Scanner<'a> {
    bytes: &'a [u8],
    pos: usize,
    line: i64,
    column: i64,
}

impl<'a> Scanner<'a> {
    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.pos).copied()
    }
    /// The next character, moving over it. A newline starts a line; a carriage return before one is nothing.
    fn bump(&mut self) -> Option<char> {
        let b = self.peek()?;
        let ch = if b < 0x80 {
            self.pos += 1;
            b as char
        } else {
            let width = if b >= 0xF0 { 4 } else if b >= 0xE0 { 3 } else { 2 };
            let s = std::str::from_utf8(&self.bytes[self.pos..(self.pos + width).min(self.bytes.len())]).ok()?;
            let ch = s.chars().next()?;
            self.pos += ch.len_utf8();
            ch
        };
        if ch == '\n' {
            self.line += 1;
            self.column = 1;
        } else if ch != '\r' {
            self.column += 1;
        }
        Some(ch)
    }
    fn skip_ws(&mut self) {
        while matches!(self.peek(), Some(b' ' | b'\t' | b'\n' | b'\r')) {
            self.bump();
        }
    }
    fn here(&self) -> (i64, i64) {
        (self.line, self.column)
    }
    fn fail(&self, what: &str) -> String {
        format!("{}:{}:{}: {what}", crate::workspace::PROJECT_FILE, self.line, self.column)
    }
    fn expect(&mut self, ch: char) -> Result<(), String> {
        match self.bump() {
            Some(c) if c == ch => Ok(()),
            Some(c) => Err(format!("{}: expected {ch:?}, found {c:?}", self.fail("not JSON"))),
            None => Err(self.fail("unexpected end")),
        }
    }
    /// A string that starts here: its characters, escapes decoded as JSON decodes the plain ones.
    fn string(&mut self) -> Result<String, String> {
        self.expect('"')?;
        let mut out = String::new();
        loop {
            match self.bump() {
                None => return Err(self.fail("a string does not end")),
                Some('"') => return Ok(out),
                Some('\\') => match self.bump() {
                    Some('"') => out.push('"'),
                    Some('\\') => out.push('\\'),
                    Some('/') => out.push('/'),
                    Some('b') => out.push('\u{8}'),
                    Some('f') => out.push('\u{c}'),
                    Some('n') => out.push('\n'),
                    Some('r') => out.push('\r'),
                    Some('t') => out.push('\t'),
                    Some('u') => {
                        let mut code = 0u32;
                        for _ in 0..4 {
                            let c = self.bump().ok_or_else(|| self.fail("a \\u escape does not end"))?;
                            code = code * 16 + c.to_digit(16).ok_or_else(|| self.fail("not a hexadecimal digit in a \\u escape"))?;
                        }
                        // A surrogate pair is two escapes; a lone one is kept as its replacement character.
                        out.push(char::from_u32(code).unwrap_or('\u{fffd}'));
                    }
                    _ => return Err(self.fail("not a JSON escape")),
                },
                Some(c) => out.push(c),
            }
        }
    }
    fn value(&mut self, pointer: &mut String, out: &mut BTreeMap<String, Span>) -> Result<(), String> {
        self.skip_ws();
        let (start_line, start_column) = self.here();
        let value = |s: &Self| Range { start_line, start_column, end_line: s.line, end_column: s.column };
        match self.peek() {
            Some(b'{') => {
                self.bump();
                loop {
                    self.skip_ws();
                    if self.peek() == Some(b'}') {
                        self.bump();
                        break;
                    }
                    let key_start = self.here();
                    let name = self.string()?;
                    let key = Range { start_line: key_start.0, start_column: key_start.1, end_line: self.line, end_column: self.column };
                    self.skip_ws();
                    self.expect(':')?;
                    let at = pointer.len();
                    pointer.push('/');
                    pointer.push_str(&name);
                    self.skip_ws();
                    self.value(pointer, out)?;
                    let child = out.get(pointer.as_str()).copied();
                    if let Some(span) = child {
                        out.insert(pointer.clone(), Span { key: Some(key), value: span.value });
                    }
                    pointer.truncate(at);
                    self.skip_ws();
                    match self.peek() {
                        Some(b',') => {
                            self.bump();
                        }
                        Some(b'}') => {
                            self.bump();
                            break;
                        }
                        _ => return Err(self.fail("expected , or }")),
                    }
                }
            }
            Some(b'[') => {
                self.bump();
                let mut i = 0usize;
                loop {
                    self.skip_ws();
                    if self.peek() == Some(b']') {
                        self.bump();
                        break;
                    }
                    let at = pointer.len();
                    pointer.push('/');
                    pointer.push_str(&i.to_string());
                    self.value(pointer, out)?;
                    pointer.truncate(at);
                    i += 1;
                    self.skip_ws();
                    match self.peek() {
                        Some(b',') => {
                            self.bump();
                        }
                        Some(b']') => {
                            self.bump();
                            break;
                        }
                        _ => return Err(self.fail("expected , or ]")),
                    }
                }
            }
            Some(b'"') => {
                self.string()?;
            }
            Some(b'-' | b'0'..=b'9') => {
                while matches!(self.peek(), Some(b'-' | b'+' | b'.' | b'e' | b'E' | b'0'..=b'9')) {
                    self.bump();
                }
            }
            Some(b't') => self.literal("true")?,
            Some(b'f') => self.literal("false")?,
            Some(b'n') => self.literal("null")?,
            _ => return Err(self.fail("not JSON")),
        }
        out.insert(pointer.clone(), Span { key: None, value: value(self) });
        Ok(())
    }
    fn literal(&mut self, word: &str) -> Result<(), String> {
        for expected in word.chars() {
            match self.bump() {
                Some(c) if c == expected => {}
                _ => return Err(self.fail("not JSON")),
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_field_is_found_by_the_identifiers_of_its_definition() {
        let text = "{\n  \"rules\": [\n    {\"id\": \"a:b\", \"condition\": {\"op\": \"lt\"}},\n    {\"id\": \"a:c\"}\n  ],\n  \"seed\": 3\n}\n";
        let doc = nexus::json::parse(text).unwrap();
        let index = Index::parse("project.json", text).unwrap();
        let span = index.locate(&doc, "rules/a:b/condition/op").unwrap().whole();
        // From the quote of `"op"` to the end of `"lt"`.
        assert_eq!((span.start_line, span.start_column, span.end_line, span.end_column), (3, 33, 3, 43));
        assert_eq!(index.locate(&doc, "rules/a:b/condition/op").map(|s| s.key.map(|k| k.start_column)), Some(Some(33)));
        let span = index.locate(&doc, "rules/#1").unwrap().whole();
        assert_eq!((span.start_line, span.start_column), (4, 5));
        // A field the document lacks: its definition.
        let span = index.locate(&doc, "rules/a:c/condition").unwrap().whole();
        assert_eq!(span.start_line, 4);
        let span = index.locate(&doc, "seed").unwrap();
        assert_eq!((span.value.start_line, span.value.start_column), (6, 11));
        assert!(index.locate(&doc, "nowhere").is_some(), "the document itself");
    }
}
