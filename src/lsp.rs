//! Minimal Language Server Protocol foundation for RAM (`ram lsp`).
//!
//! The server is intentionally dependency-free: it speaks JSON-RPC 2.0 over
//! stdio with `Content-Length` framing and supports the first editor workflow
//! slice: document sync, diagnostics (checker + linter), formatting, basic
//! keyword/builtin completion, hover, go-to-definition, document symbols, and
//! find references. It is not a full IDE protocol implementation.

use std::collections::{HashMap, HashSet};
use std::io::{self, BufRead, Write};
use std::path::{Path, PathBuf};

use crate::lexicon;
use crate::token::Tok;
use crate::{builtins, codegen, fmt, interp, lint, loader, project};

// ---------------------------------------------------------------------------
// Small JSON implementation (no external crates)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq)]
enum Json {
    Null,
    Bool(bool),
    Num(f64),
    Str(String),
    Arr(Vec<Json>),
    Obj(Vec<(String, Json)>),
}

impl Json {
    fn obj(pairs: Vec<(&str, Json)>) -> Json {
        Json::Obj(pairs.into_iter().map(|(k, v)| (k.to_string(), v)).collect())
    }

    fn get(&self, key: &str) -> Option<&Json> {
        match self {
            Json::Obj(pairs) => pairs.iter().find(|(k, _)| k == key).map(|(_, v)| v),
            _ => None,
        }
    }

    fn as_str(&self) -> Option<&str> {
        match self {
            Json::Str(s) => Some(s),
            _ => None,
        }
    }

    fn as_i64(&self) -> Option<i64> {
        match self {
            Json::Num(n) if n.is_finite() => Some(*n as i64),
            _ => None,
        }
    }

    fn as_arr(&self) -> Option<&[Json]> {
        match self {
            Json::Arr(items) => Some(items),
            _ => None,
        }
    }

    fn stringify(&self) -> String {
        let mut out = String::new();
        write_json(self, &mut out);
        out
    }
}

fn write_json_str(s: &str, out: &mut String) {
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '\u{08}' => out.push_str("\\b"),
            '\u{0C}' => out.push_str("\\f"),
            c if (c as u32) < 0x20 => {
                out.push_str(&format!("\\u{:04x}", c as u32));
            }
            c => out.push(c),
        }
    }
    out.push('"');
}

fn write_json(j: &Json, out: &mut String) {
    match j {
        Json::Null => out.push_str("null"),
        Json::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
        Json::Num(n) => {
            if !n.is_finite() {
                out.push_str("null");
            } else if n.fract() == 0.0 && n.abs() < 9_000_000_000_000_000.0 {
                out.push_str(&format!("{}", *n as i64));
            } else {
                out.push_str(&n.to_string());
            }
        }
        Json::Str(s) => write_json_str(s, out),
        Json::Arr(items) => {
            out.push('[');
            for (i, item) in items.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                write_json(item, out);
            }
            out.push(']');
        }
        Json::Obj(pairs) => {
            out.push('{');
            for (i, (k, v)) in pairs.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                write_json_str(k, out);
                out.push(':');
                write_json(v, out);
            }
            out.push('}');
        }
    }
}

struct JsonParser<'a> {
    src: &'a str,
    pos: usize,
}

impl<'a> JsonParser<'a> {
    fn new(src: &'a str) -> Self {
        JsonParser { src, pos: 0 }
    }

    fn skip_ws(&mut self) {
        let bytes = self.src.as_bytes();
        while self.pos < bytes.len() && matches!(bytes[self.pos], b' ' | b'\n' | b'\r' | b'\t') {
            self.pos += 1;
        }
    }

    fn parse(&mut self) -> Result<Json, String> {
        self.skip_ws();
        let value = self.parse_value()?;
        self.skip_ws();
        if self.pos != self.src.len() {
            return Err(format!("unexpected trailing JSON at byte {}", self.pos));
        }
        Ok(value)
    }

    fn peek(&self) -> Option<u8> {
        self.src.as_bytes().get(self.pos).copied()
    }

    fn parse_value(&mut self) -> Result<Json, String> {
        match self.peek() {
            Some(b'n') => {
                self.expect_literal("null")?;
                Ok(Json::Null)
            }
            Some(b't') => {
                self.expect_literal("true")?;
                Ok(Json::Bool(true))
            }
            Some(b'f') => {
                self.expect_literal("false")?;
                Ok(Json::Bool(false))
            }
            Some(b'"') => Ok(Json::Str(self.parse_string()?)),
            Some(b'[') => self.parse_array(),
            Some(b'{') => self.parse_object(),
            Some(b'-' | b'0'..=b'9') => self.parse_number(),
            Some(c) => Err(format!(
                "unexpected JSON byte `{}` at {}",
                c as char, self.pos
            )),
            None => Err("unexpected end of JSON".to_string()),
        }
    }

    fn expect_literal(&mut self, lit: &str) -> Result<(), String> {
        if self.src[self.pos..].starts_with(lit) {
            self.pos += lit.len();
            Ok(())
        } else {
            Err(format!("invalid JSON literal at byte {}", self.pos))
        }
    }

    fn parse_string(&mut self) -> Result<String, String> {
        if self.peek() != Some(b'"') {
            return Err(format!("expected JSON string at byte {}", self.pos));
        }
        self.pos += 1;
        let mut out = String::new();
        while self.pos < self.src.len() {
            let b = self.src.as_bytes()[self.pos];
            if b == b'"' {
                self.pos += 1;
                return Ok(out);
            }
            if b == b'\\' {
                self.pos += 1;
                let esc = self
                    .peek()
                    .ok_or_else(|| "unterminated JSON escape".to_string())?;
                self.pos += 1;
                match esc {
                    b'"' => out.push('"'),
                    b'\\' => out.push('\\'),
                    b'/' => out.push('/'),
                    b'b' => out.push('\u{08}'),
                    b'f' => out.push('\u{0C}'),
                    b'n' => out.push('\n'),
                    b'r' => out.push('\r'),
                    b't' => out.push('\t'),
                    b'u' => {
                        let hi = self.parse_hex4()?;
                        let code = if (0xD800..=0xDBFF).contains(&hi) {
                            if self.peek() != Some(b'\\') {
                                return Err("unpaired high surrogate in JSON string".to_string());
                            }
                            self.pos += 1;
                            if self.peek() != Some(b'u') {
                                return Err("unpaired high surrogate in JSON string".to_string());
                            }
                            self.pos += 1;
                            let lo = self.parse_hex4()?;
                            if !(0xDC00..=0xDFFF).contains(&lo) {
                                return Err("invalid low surrogate in JSON string".to_string());
                            }
                            0x10000 + (((hi as u32 - 0xD800) << 10) | (lo as u32 - 0xDC00))
                        } else {
                            hi as u32
                        };
                        let ch = char::from_u32(code)
                            .ok_or_else(|| "invalid Unicode escape in JSON string".to_string())?;
                        out.push(ch);
                    }
                    other => {
                        return Err(format!("unknown JSON escape `\\{}`", other as char));
                    }
                }
                continue;
            }
            let ch = self.src[self.pos..]
                .chars()
                .next()
                .ok_or_else(|| "invalid UTF-8 in JSON string".to_string())?;
            out.push(ch);
            self.pos += ch.len_utf8();
        }
        Err("unterminated JSON string".to_string())
    }

    fn parse_hex4(&mut self) -> Result<u16, String> {
        if self.pos + 4 > self.src.len() {
            return Err("truncated Unicode escape in JSON string".to_string());
        }
        let hex = &self.src[self.pos..self.pos + 4];
        let val = u16::from_str_radix(hex, 16)
            .map_err(|_| format!("invalid Unicode escape `{}`", hex))?;
        self.pos += 4;
        Ok(val)
    }

    fn parse_number(&mut self) -> Result<Json, String> {
        let start = self.pos;
        if self.peek() == Some(b'-') {
            self.pos += 1;
        }
        while matches!(self.peek(), Some(b'0'..=b'9')) {
            self.pos += 1;
        }
        if self.peek() == Some(b'.') {
            self.pos += 1;
            while matches!(self.peek(), Some(b'0'..=b'9')) {
                self.pos += 1;
            }
        }
        if matches!(self.peek(), Some(b'e' | b'E')) {
            self.pos += 1;
            if matches!(self.peek(), Some(b'+' | b'-')) {
                self.pos += 1;
            }
            while matches!(self.peek(), Some(b'0'..=b'9')) {
                self.pos += 1;
            }
        }
        let text = &self.src[start..self.pos];
        let n = text
            .parse::<f64>()
            .map_err(|_| format!("invalid JSON number `{}`", text))?;
        Ok(Json::Num(n))
    }

    fn parse_array(&mut self) -> Result<Json, String> {
        self.pos += 1;
        let mut items = Vec::new();
        self.skip_ws();
        if self.peek() == Some(b']') {
            self.pos += 1;
            return Ok(Json::Arr(items));
        }
        loop {
            let value = self.parse_value()?;
            items.push(value);
            self.skip_ws();
            match self.peek() {
                Some(b',') => {
                    self.pos += 1;
                    self.skip_ws();
                }
                Some(b']') => {
                    self.pos += 1;
                    return Ok(Json::Arr(items));
                }
                _ => return Err(format!("expected `,` or `]` at byte {}", self.pos)),
            }
        }
    }

    fn parse_object(&mut self) -> Result<Json, String> {
        self.pos += 1;
        let mut pairs = Vec::new();
        self.skip_ws();
        if self.peek() == Some(b'}') {
            self.pos += 1;
            return Ok(Json::Obj(pairs));
        }
        loop {
            self.skip_ws();
            let key = self.parse_string()?;
            self.skip_ws();
            if self.peek() != Some(b':') {
                return Err(format!("expected `:` at byte {}", self.pos));
            }
            self.pos += 1;
            self.skip_ws();
            let value = self.parse_value()?;
            pairs.push((key, value));
            self.skip_ws();
            match self.peek() {
                Some(b',') => {
                    self.pos += 1;
                }
                Some(b'}') => {
                    self.pos += 1;
                    return Ok(Json::Obj(pairs));
                }
                _ => return Err(format!("expected `,` or `}}` at byte {}", self.pos)),
            }
        }
    }
}

fn parse_json(text: &str) -> Result<Json, String> {
    JsonParser::new(text).parse()
}

// ---------------------------------------------------------------------------
// JSON-RPC/LSP framing
// ---------------------------------------------------------------------------

fn read_message<R: BufRead>(reader: &mut R) -> Result<Option<String>, String> {
    let mut content_length: Option<usize> = None;
    loop {
        let mut line = String::new();
        let n = reader
            .read_line(&mut line)
            .map_err(|e| format!("LSP read error: {}", e))?;
        if n == 0 {
            if content_length.is_none() {
                return Ok(None);
            }
            return Err("unexpected end of LSP header stream".to_string());
        }
        let trimmed = line.trim_end_matches(['\r', '\n']);
        if trimmed.is_empty() {
            if content_length.is_some() {
                break;
            }
            continue;
        }
        if let Some((name, value)) = trimmed.split_once(':') {
            if name.eq_ignore_ascii_case("Content-Length") {
                let len = value
                    .trim()
                    .parse::<usize>()
                    .map_err(|_| format!("invalid Content-Length `{}`", value.trim()))?;
                content_length = Some(len);
            }
        }
    }
    let len = content_length.ok_or_else(|| "missing Content-Length header".to_string())?;
    let mut buf = vec![0u8; len];
    reader
        .read_exact(&mut buf)
        .map_err(|e| format!("LSP body read error: {}", e))?;
    String::from_utf8(buf)
        .map(Some)
        .map_err(|_| "LSP body is not valid UTF-8".to_string())
}

fn write_message<W: Write>(writer: &mut W, message: &Json) -> Result<(), String> {
    let body = message.stringify();
    write!(writer, "Content-Length: {}\r\n\r\n{}", body.len(), body)
        .map_err(|e| format!("LSP write error: {}", e))?;
    writer
        .flush()
        .map_err(|e| format!("LSP flush error: {}", e))
}

fn send_response<W: Write>(writer: &mut W, id: Json, result: Json) -> Result<(), String> {
    let msg = Json::obj(vec![
        ("jsonrpc", Json::Str("2.0".to_string())),
        ("id", id),
        ("result", result),
    ]);
    write_message(writer, &msg)
}

fn send_error<W: Write>(
    writer: &mut W,
    id: Json,
    code: i64,
    message: String,
) -> Result<(), String> {
    let msg = Json::obj(vec![
        ("jsonrpc", Json::Str("2.0".to_string())),
        ("id", id),
        (
            "error",
            Json::obj(vec![
                ("code", Json::Num(code as f64)),
                ("message", Json::Str(message)),
            ]),
        ),
    ]);
    write_message(writer, &msg)
}

fn send_notification<W: Write>(writer: &mut W, method: &str, params: Json) -> Result<(), String> {
    let msg = Json::obj(vec![
        ("jsonrpc", Json::Str("2.0".to_string())),
        ("method", Json::Str(method.to_string())),
        ("params", params),
    ]);
    write_message(writer, &msg)
}

// ---------------------------------------------------------------------------
// URI and position helpers
// ---------------------------------------------------------------------------

fn percent_decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out: Vec<u8> = Vec::with_capacity(bytes.len());
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            let hex = std::str::from_utf8(&bytes[i + 1..i + 3]).unwrap_or("");
            if let Ok(v) = u8::from_str_radix(hex, 16) {
                out.push(v);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).to_string()
}

fn uri_to_path(uri: &str) -> Option<PathBuf> {
    let rest = uri.strip_prefix("file://")?;
    let rest = rest.strip_prefix("localhost").unwrap_or(rest);
    Some(PathBuf::from(percent_decode(rest)))
}

fn is_ident_char(c: char) -> bool {
    c.is_alphanumeric()
        || c == '_'
        || ('\u{0900}'..='\u{097F}').contains(&c)
        || c == '\u{200C}'
        || c == '\u{200D}'
}

fn offset_from_position(text: &str, line: usize, character: usize) -> usize {
    let mut line_start = 0usize;
    for _ in 0..line {
        match text[line_start..].find('\n') {
            Some(idx) => line_start += idx + 1,
            None => return text.len(),
        }
    }
    let line_end = text[line_start..]
        .find('\n')
        .map(|i| line_start + i)
        .unwrap_or(text.len());
    let mut utf16 = 0usize;
    let mut offset = line_start;
    for (rel, c) in text[line_start..line_end].char_indices() {
        let width = c.len_utf16();
        if utf16 + width > character {
            break;
        }
        utf16 += width;
        offset = line_start + rel + c.len_utf8();
    }
    offset
}

fn end_position(text: &str) -> (usize, usize) {
    let mut line = 0usize;
    let mut col = 0usize;
    for c in text.chars() {
        if c == '\n' {
            line += 1;
            col = 0;
        } else {
            col += c.len_utf16();
        }
    }
    (line, col)
}

fn range_json(sl: usize, sc: usize, el: usize, ec: usize) -> Json {
    Json::obj(vec![
        (
            "start",
            Json::obj(vec![
                ("line", Json::Num(sl as f64)),
                ("character", Json::Num(sc as f64)),
            ]),
        ),
        (
            "end",
            Json::obj(vec![
                ("line", Json::Num(el as f64)),
                ("character", Json::Num(ec as f64)),
            ]),
        ),
    ])
}

// ---------------------------------------------------------------------------
// Diagnostics
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq)]
struct Diag {
    line: usize,
    col: Option<usize>,
    severity: u8,
    code: Option<&'static str>,
    message: String,
}

fn parse_diagnostic(raw: &str, root_display: &str) -> Diag {
    let humanized = loader::humanize_error(raw);
    let mut s = humanized.as_str();
    let prefix = format!("{}:", root_display);
    if let Some(rest) = s.strip_prefix(&prefix) {
        s = rest;
    }
    if let Some((first, rest)) = s.split_once(':') {
        if let Ok(line) = first.trim().parse::<usize>() {
            if let Some((second, rest2)) = rest.split_once(':') {
                if let Ok(col) = second.trim().parse::<usize>() {
                    return Diag {
                        line,
                        col: Some(col),
                        severity: 1,
                        code: Some("RAM"),
                        message: rest2.trim().to_string(),
                    };
                }
            }
            return Diag {
                line,
                col: None,
                severity: 1,
                code: Some("RAM"),
                message: rest.trim().to_string(),
            };
        }
    }
    Diag {
        line: 1,
        col: None,
        severity: 1,
        code: Some("RAM"),
        message: humanized,
    }
}

fn diagnose_document(src: &str, path: Option<&Path>, workspace_root: Option<&Path>) -> Vec<Diag> {
    let virtual_path = match path {
        Some(p) => p.to_path_buf(),
        None => {
            let base = workspace_root
                .map(|p| p.to_path_buf())
                .or_else(|| std::env::current_dir().ok())
                .unwrap_or_else(|| PathBuf::from("."));
            base.join("untitled.ram")
        }
    };
    let display = virtual_path.to_string_lossy().to_string();
    let start_dir = virtual_path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    let loaded = if let Some(root) = project::find_project_root(start_dir) {
        match project::resolve_project(&root, true) {
            Ok(proj) => {
                let pkg = project::package_for_file(&proj, &virtual_path);
                loader::load_program_with_source(&display, src, Some(&proj.env), Some(&pkg))
            }
            Err(e) => Err(e),
        }
    } else {
        loader::load_program_with_source(&display, src, None, None)
    };
    let prog = match loaded {
        Ok(p) => p,
        Err(e) => return vec![parse_diagnostic(&e, &display)],
    };
    if let Err(e) = interp::static_validate(&prog) {
        return vec![parse_diagnostic(&e, &display)];
    }
    if let Err(e) = codegen::generate(&prog) {
        return vec![parse_diagnostic(&e, &display)];
    }
    match lint::lint_source(src) {
        Ok(warnings) => warnings
            .into_iter()
            .map(|w| Diag {
                line: w.line,
                col: Some(w.col),
                severity: 2,
                code: Some(w.code),
                message: w.message,
            })
            .collect(),
        Err(e) => vec![parse_diagnostic(&e, &display)],
    }
}

fn diagnostic_json(text: &str, diag: &Diag) -> Json {
    let lines: Vec<&str> = text.split('\n').collect();
    let line0 = diag
        .line
        .saturating_sub(1)
        .min(lines.len().saturating_sub(1));
    let line = lines.get(line0).copied().unwrap_or("");
    let chars: Vec<char> = line.chars().collect();
    let (sl, sc, el, ec) = if let Some(col1) = diag.col {
        let idx = col1.saturating_sub(1).min(chars.len());
        let start_u: usize = chars[..idx].iter().map(|c| c.len_utf16()).sum();
        let width = chars.get(idx).map(|c| c.len_utf16()).unwrap_or(1);
        (line0, start_u, line0, start_u + width)
    } else {
        (line0, 0, line0, line.encode_utf16().count())
    };
    let mut pairs = vec![
        ("range", range_json(sl, sc, el, ec)),
        ("severity", Json::Num(diag.severity as f64)),
        ("source", Json::Str("ram".to_string())),
        ("message", Json::Str(diag.message.clone())),
    ];
    if let Some(code) = diag.code {
        pairs.push(("code", Json::Str(code.to_string())));
    }
    Json::obj(pairs)
}

// ---------------------------------------------------------------------------
// Completion and formatting
// ---------------------------------------------------------------------------

fn completion_list(text: &str, line: usize, character: usize) -> Json {
    let offset = offset_from_position(text, line, character);
    let mut prefix_start = offset;
    for (idx, c) in text[..offset].char_indices().rev() {
        if is_ident_char(c) {
            prefix_start = idx;
        } else {
            break;
        }
    }
    let prefix = &text[prefix_start..offset];
    let mut seen: HashSet<String> = HashSet::new();
    let mut items: Vec<Json> = Vec::new();
    let mut add = |label: &str, kind: f64, detail: String| {
        if label.is_empty() || !label.starts_with(prefix) || !seen.insert(label.to_string()) {
            return;
        }
        items.push(Json::obj(vec![
            ("label", Json::Str(label.to_string())),
            ("kind", Json::Num(kind)),
            ("detail", Json::Str(detail)),
        ]));
    };
    for entry in lexicon::KEYWORDS {
        for form in [
            entry.english,
            entry.sanskrit_ascii,
            entry.sanskrit_iast,
            entry.sanskrit_devanagari,
        ] {
            add(form, 14.0, "RAM keyword".to_string());
        }
    }
    for entry in builtins::BUILTINS {
        for form in [
            entry.english,
            entry.sanskrit_ascii,
            entry.sanskrit_iast,
            entry.sanskrit_devanagari,
        ] {
            add(form, 3.0, format!("RAM builtin -> {}", entry.canonical));
        }
    }
    Json::Arr(items)
}

fn formatting_edits(text: &str) -> Json {
    match fmt::format_source(text) {
        Ok(formatted) if formatted != text => {
            let (el, ec) = end_position(text);
            Json::Arr(vec![Json::obj(vec![
                ("range", range_json(0, 0, el, ec)),
                ("newText", Json::Str(formatted)),
            ])])
        }
        _ => Json::Arr(Vec::new()),
    }
}

// ---------------------------------------------------------------------------
// Hover and go-to-definition (Stage 2)
// ---------------------------------------------------------------------------

struct SymbolDef {
    name: String,
    kind: &'static str,
    signature: String,
    doc: Option<String>,
    line: usize,
    start_col: usize,
    end_col: usize,
}

fn word_at_position(text: &str, line: usize, character: usize) -> Option<(String, usize, usize, usize)> {
    let lines: Vec<&str> = text.split('\n').collect();
    let line_str = lines.get(line)?.trim_end_matches('\r');
    let line_chars: Vec<(usize, char)> = line_str.char_indices().collect();
    if line_chars.is_empty() {
        return None;
    }

    // Convert UTF-16 column to char index.
    let mut u16_col = 0usize;
    let mut char_idx = line_chars.len();
    for (i, (_, c)) in line_chars.iter().enumerate() {
        let w = c.len_utf16();
        if u16_col + w > character {
            char_idx = i;
            break;
        }
        u16_col += w;
    }
    if char_idx >= line_chars.len() || !is_ident_char(line_chars[char_idx].1) {
        if char_idx > 0 && is_ident_char(line_chars[char_idx - 1].1) {
            char_idx -= 1;
        } else {
            return None;
        }
    }

    let mut start = char_idx;
    while start > 0 && is_ident_char(line_chars[start - 1].1) {
        start -= 1;
    }
    let mut end = char_idx + 1;
    while end < line_chars.len() && is_ident_char(line_chars[end].1) {
        end += 1;
    }

    let start_byte = line_chars[start].0;
    let end_byte = if end < line_chars.len() {
        line_chars[end].0
    } else {
        line_str.len()
    };
    let word = line_str[start_byte..end_byte].to_string();
    let start_u16: usize = line_chars[..start].iter().map(|(_, c)| c.len_utf16()).sum();
    let end_u16: usize = line_chars[..end].iter().map(|(_, c)| c.len_utf16()).sum();
    Some((word, line, start_u16, end_u16))
}

fn first_ident_after(line_str: &str, from_byte: usize) -> Option<(String, usize, usize)> {
    let mut iter = line_str[from_byte..].char_indices().peekable();
    while let Some((_, c)) = iter.peek().copied() {
        if is_ident_char(c) {
            break;
        }
        iter.next();
    }
    let (rel_start, _) = iter.peek().copied()?;
    let mut rel_end = rel_start;
    for (idx, c) in iter {
        if is_ident_char(c) {
            rel_end = idx + c.len_utf8();
        } else {
            break;
        }
    }
    let abs_start = from_byte + rel_start;
    let abs_end = from_byte + rel_end;
    let name = line_str[abs_start..abs_end].to_string();
    let start_u16 = line_str[..abs_start].encode_utf16().count();
    let end_u16 = line_str[..abs_end].encode_utf16().count();
    Some((name, start_u16, end_u16))
}

fn leading_word(s: &str, from_byte: usize) -> Option<(&str, usize, usize)> {
    let rest = &s[from_byte..];
    let mut iter = rest.char_indices().peekable();
    while let Some((_, c)) = iter.peek().copied() {
        if !c.is_whitespace() {
            break;
        }
        iter.next();
    }
    let (rel_start, first) = iter.peek().copied()?;
    if !is_ident_char(first) {
        return None;
    }
    let mut rel_end = rel_start;
    for (idx, c) in iter {
        if is_ident_char(c) {
            rel_end = idx + c.len_utf8();
        } else {
            break;
        }
    }
    Some((
        &rest[rel_start..rel_end],
        from_byte + rel_start,
        from_byte + rel_end,
    ))
}

fn index_symbols(text: &str) -> Vec<SymbolDef> {
    let mut symbols = Vec::new();
    let mut pending_doc: Vec<String> = Vec::new();

    for (line_idx, raw_line) in text.split('\n').enumerate() {
        let line_str = raw_line.trim_end_matches('\r');
        let trimmed = line_str.trim_start();
        if let Some(comment) = trimmed.strip_prefix("//") {
            let doc_line = comment
                .strip_prefix('/')
                .unwrap_or(comment)
                .trim()
                .to_string();
            pending_doc.push(doc_line);
            continue;
        }
        if trimmed.is_empty() {
            pending_doc.clear();
            continue;
        }

        let doc = if pending_doc.is_empty() {
            None
        } else {
            Some(pending_doc.join("\n"))
        };
        pending_doc.clear();

        let mut cursor = 0usize;
        let mut kind: Option<&'static str> = None;

        while let Some((word, _, end_b)) = leading_word(line_str, cursor) {
            match lexicon::lookup(word) {
                Some(Tok::Pub) | Some(Tok::Async) => {
                    cursor = end_b;
                }
                Some(Tok::Fn) => {
                    kind = Some("function");
                    cursor = end_b;
                    break;
                }
                Some(Tok::Struct) => {
                    kind = Some("struct");
                    cursor = end_b;
                    break;
                }
                Some(Tok::Enum) => {
                    kind = Some("enum");
                    cursor = end_b;
                    break;
                }
                Some(Tok::Trait) => {
                    kind = Some("trait");
                    cursor = end_b;
                    break;
                }
                Some(Tok::Let) | Some(Tok::Mut) => {
                    kind = Some("variable");
                    cursor = end_b;
                    // Skip optional `mut` after `let`.
                    if let Some((next_w, _, next_end)) = leading_word(line_str, cursor) {
                        if matches!(lexicon::lookup(next_w), Some(Tok::Mut)) {
                            cursor = next_end;
                        }
                    }
                    break;
                }
                _ => break,
            }
        }

        let Some(kind) = kind else {
            continue;
        };
        let Some((name, start_col, end_col)) = first_ident_after(line_str, cursor) else {
            continue;
        };
        let signature = if kind == "function" {
            trimmed
                .split('{')
                .next()
                .unwrap_or(trimmed)
                .trim()
                .to_string()
        } else {
            trimmed.trim_end_matches('{').trim().to_string()
        };
        symbols.push(SymbolDef {
            name,
            kind,
            signature,
            doc,
            line: line_idx,
            start_col,
            end_col,
        });
    }

    symbols
}

fn format_alias_forms(en: &str, sa: &str, iast: &str, deva: &str) -> String {
    let mut forms: Vec<&str> = Vec::new();
    for f in [en, sa, iast, deva] {
        if !f.is_empty() && !forms.contains(&f) {
            forms.push(f);
        }
    }
    forms.join(" / ")
}

fn hover_for(text: &str, line: usize, character: usize) -> Json {
    let Some((word, sl, sc, ec)) = word_at_position(text, line, character) else {
        return Json::Null;
    };

    let markdown = if let Some(sym) = index_symbols(text).into_iter().find(|s| s.name == word) {
        let mut md = format!("```ram\n{}\n```\n*{}*", sym.signature, sym.kind);
        if let Some(doc) = sym.doc {
            md.push_str("\n\n");
            md.push_str(&doc);
        }
        Some(md)
    } else if let Some(entry) = lexicon::KEYWORDS.iter().find(|k| {
        k.english == word
            || k.sanskrit_ascii == word
            || k.sanskrit_iast == word
            || k.sanskrit_devanagari == word
    }) {
        let aliases = format_alias_forms(
            entry.english,
            entry.sanskrit_ascii,
            entry.sanskrit_iast,
            entry.sanskrit_devanagari,
        );
        Some(format!("**keyword** `{aliases}`\n\n{}", entry.gloss))
    } else if let Some(entry) = builtins::BUILTINS.iter().find(|b| {
        b.canonical == word
            || b.english == word
            || b.sanskrit_ascii == word
            || b.sanskrit_iast == word
            || b.sanskrit_devanagari == word
    }) {
        let aliases = format_alias_forms(
            entry.english,
            entry.sanskrit_ascii,
            entry.sanskrit_iast,
            entry.sanskrit_devanagari,
        );
        Some(format!(
            "**builtin** `{}`\n\nAliases: `{aliases}`",
            entry.canonical
        ))
    } else {
        None
    };

    let Some(value) = markdown else {
        return Json::Null;
    };
    Json::obj(vec![
        (
            "contents",
            Json::obj(vec![
                ("kind", Json::Str("markdown".to_string())),
                ("value", Json::Str(value)),
            ]),
        ),
        ("range", range_json(sl, sc, sl, ec)),
    ])
}

fn definition_for(uri: &str, text: &str, line: usize, character: usize) -> Json {
    let Some((word, _, _, _)) = word_at_position(text, line, character) else {
        return Json::Null;
    };
    let Some(sym) = index_symbols(text).into_iter().find(|s| s.name == word) else {
        return Json::Null;
    };
    Json::obj(vec![
        ("uri", Json::Str(uri.to_string())),
        ("range", range_json(sym.line, sym.start_col, sym.line, sym.end_col)),
    ])
}

fn lsp_symbol_kind(kind: &str) -> f64 {
    match kind {
        "function" => 12.0, // Function
        "struct" => 23.0,   // Struct
        "enum" => 10.0,     // Enum
        "trait" => 11.0,    // Interface
        "variable" => 13.0, // Variable
        _ => 13.0,
    }
}

fn document_symbols(text: &str) -> Json {
    let items: Vec<Json> = index_symbols(text)
        .into_iter()
        .map(|sym| {
            let line_len = text
                .split('\n')
                .nth(sym.line)
                .map(|l| l.trim_end_matches('\r').encode_utf16().count())
                .unwrap_or(sym.end_col);
            Json::obj(vec![
                ("name", Json::Str(sym.name)),
                ("detail", Json::Str(sym.signature)),
                ("kind", Json::Num(lsp_symbol_kind(sym.kind))),
                ("range", range_json(sym.line, 0, sym.line, line_len)),
                (
                    "selectionRange",
                    range_json(sym.line, sym.start_col, sym.line, sym.end_col),
                ),
            ])
        })
        .collect();
    Json::Arr(items)
}

/// Find all identifier references matching `word` in `text`, ignoring string
/// literals and line/block comments.
fn find_references(
    uri: &str,
    text: &str,
    line: usize,
    character: usize,
    include_declaration: bool,
) -> Json {
    let Some((target, _, _, _)) = word_at_position(text, line, character) else {
        return Json::Arr(Vec::new());
    };
    let decl_pos = if !include_declaration {
        index_symbols(text)
            .into_iter()
            .find(|s| s.name == target)
            .map(|s| (s.line, s.start_col, s.end_col))
    } else {
        None
    };

    let mut locations: Vec<Json> = Vec::new();
    let mut cur_line = 0usize;
    let mut cur_u16 = 0usize;
    let mut in_str = false;
    let mut in_line_comment = false;
    let mut in_block_comment = false;
    let mut chars = text.char_indices().peekable();

    while let Some((byte_idx, c)) = chars.next() {
        if in_line_comment {
            if c == '\n' {
                in_line_comment = false;
                cur_line += 1;
                cur_u16 = 0;
            } else {
                cur_u16 += c.len_utf16();
            }
            continue;
        }
        if in_block_comment {
            if c == '\n' {
                cur_line += 1;
                cur_u16 = 0;
            } else if c == '*' && chars.peek().map(|&(_, nc)| nc) == Some('/') {
                chars.next();
                cur_u16 += 2;
                in_block_comment = false;
            } else {
                cur_u16 += c.len_utf16();
            }
            continue;
        }
        if in_str {
            if c == '\\' {
                cur_u16 += c.len_utf16();
                if let Some((_, escaped)) = chars.next() {
                    if escaped == '\n' {
                        cur_line += 1;
                        cur_u16 = 0;
                    } else {
                        cur_u16 += escaped.len_utf16();
                    }
                }
            } else if c == '"' {
                in_str = false;
                cur_u16 += c.len_utf16();
            } else if c == '\n' {
                cur_line += 1;
                cur_u16 = 0;
            } else {
                cur_u16 += c.len_utf16();
            }
            continue;
        }
        if c == '\n' {
            cur_line += 1;
            cur_u16 = 0;
            continue;
        }
        if c == '"' {
            in_str = true;
            cur_u16 += c.len_utf16();
            continue;
        }
        if c == '/' {
            if chars.peek().map(|&(_, nc)| nc) == Some('/') {
                chars.next();
                cur_u16 += 2;
                in_line_comment = true;
                continue;
            }
            if chars.peek().map(|&(_, nc)| nc) == Some('*') {
                chars.next();
                cur_u16 += 2;
                in_block_comment = true;
                continue;
            }
        }
        if is_ident_char(c) {
            let start_byte = byte_idx;
            let start_u16 = cur_u16;
            let mut end_byte = byte_idx + c.len_utf8();
            cur_u16 += c.len_utf16();
            while let Some(&(next_byte, nc)) = chars.peek() {
                if is_ident_char(nc) {
                    chars.next();
                    end_byte = next_byte + nc.len_utf8();
                    cur_u16 += nc.len_utf16();
                } else {
                    break;
                }
            }
            let ident = &text[start_byte..end_byte];
            if ident == target {
                let is_decl = decl_pos == Some((cur_line, start_u16, cur_u16));
                if !is_decl {
                    locations.push(Json::obj(vec![
                        ("uri", Json::Str(uri.to_string())),
                        ("range", range_json(cur_line, start_u16, cur_line, cur_u16)),
                    ]));
                }
            }
            continue;
        }
        cur_u16 += c.len_utf16();
    }

    Json::Arr(locations)
}

// ---------------------------------------------------------------------------
// Server loop
// ---------------------------------------------------------------------------

struct Doc {
    path: Option<PathBuf>,
    text: String,
    version: Option<i64>,
}

struct Server {
    docs: HashMap<String, Doc>,
    root_path: Option<PathBuf>,
    shutdown_requested: bool,
}

impl Server {
    fn new() -> Self {
        Server {
            docs: HashMap::new(),
            root_path: None,
            shutdown_requested: false,
        }
    }

    fn initialize_result() -> Json {
        Json::obj(vec![
            (
                "capabilities",
                Json::obj(vec![
                    ("positionEncoding", Json::Str("utf-16".to_string())),
                    (
                        "textDocumentSync",
                        Json::obj(vec![
                            ("openClose", Json::Bool(true)),
                            ("change", Json::Num(1.0)),
                        ]),
                    ),
                    ("documentFormattingProvider", Json::Bool(true)),
                    ("hoverProvider", Json::Bool(true)),
                    ("definitionProvider", Json::Bool(true)),
                    ("documentSymbolProvider", Json::Bool(true)),
                    ("referencesProvider", Json::Bool(true)),
                    (
                        "completionProvider",
                        Json::obj(vec![(
                            "triggerCharacters",
                            Json::Arr(vec![Json::Str(":".to_string()), Json::Str(".".to_string())]),
                        )]),
                    ),
                ]),
            ),
            (
                "serverInfo",
                Json::obj(vec![
                    ("name", Json::Str("ram".to_string())),
                    ("version", Json::Str(env!("CARGO_PKG_VERSION").to_string())),
                ]),
            ),
        ])
    }

    fn set_root(&mut self, params: &Json) {
        if let Some(uri) = params.get("rootUri").and_then(Json::as_str) {
            self.root_path = uri_to_path(uri);
        } else if let Some(path) = params.get("rootPath").and_then(Json::as_str) {
            self.root_path = Some(PathBuf::from(path));
        } else if let Some(folders) = params
            .get("workspaceFolders")
            .and_then(Json::as_arr)
            .and_then(|a| a.first())
        {
            if let Some(uri) = folders.get("uri").and_then(Json::as_str) {
                self.root_path = uri_to_path(uri);
            }
        }
    }

    fn did_open(&mut self, params: &Json) {
        let Some(td) = params.get("textDocument") else {
            return;
        };
        let Some(uri) = td.get("uri").and_then(Json::as_str) else {
            return;
        };
        let Some(text) = td.get("text").and_then(Json::as_str) else {
            return;
        };
        let version = td.get("version").and_then(Json::as_i64);
        self.docs.insert(
            uri.to_string(),
            Doc {
                path: uri_to_path(uri),
                text: text.to_string(),
                version,
            },
        );
    }

    fn did_change(&mut self, params: &Json) {
        let Some(td) = params.get("textDocument") else {
            return;
        };
        let Some(uri) = td.get("uri").and_then(Json::as_str) else {
            return;
        };
        let Some(changes) = params.get("contentChanges").and_then(Json::as_arr) else {
            return;
        };
        let Some(change) = changes.iter().rev().find(|c| c.get("text").is_some()) else {
            return;
        };
        let Some(text) = change.get("text").and_then(Json::as_str) else {
            return;
        };
        let version = td.get("version").and_then(Json::as_i64);
        if let Some(doc) = self.docs.get_mut(uri) {
            doc.text = text.to_string();
            doc.version = version;
        }
    }

    fn publish_diagnostics<W: Write>(&self, writer: &mut W, uri: &str) -> Result<(), String> {
        let (diag_values, version) = match self.docs.get(uri) {
            Some(doc) => {
                let diags =
                    diagnose_document(&doc.text, doc.path.as_deref(), self.root_path.as_deref());
                let values = diags
                    .iter()
                    .map(|d| diagnostic_json(&doc.text, d))
                    .collect();
                (values, doc.version)
            }
            None => (Vec::new(), None),
        };
        let mut params = vec![
            ("uri", Json::Str(uri.to_string())),
            ("diagnostics", Json::Arr(diag_values)),
        ];
        if let Some(v) = version {
            params.push(("version", Json::Num(v as f64)));
        }
        send_notification(writer, "textDocument/publishDiagnostics", Json::obj(params))
    }

    fn handle<W: Write>(&mut self, message: Json, writer: &mut W) -> Result<bool, String> {
        let method = message
            .get("method")
            .and_then(Json::as_str)
            .unwrap_or("")
            .to_string();
        let id = message.get("id").cloned();
        let params = message.get("params").cloned().unwrap_or(Json::Null);

        match method.as_str() {
            "initialize" => {
                self.set_root(&params);
                if let Some(id) = id {
                    send_response(writer, id, Self::initialize_result())?;
                }
            }
            "initialized" => {}
            "shutdown" => {
                self.shutdown_requested = true;
                if let Some(id) = id {
                    send_response(writer, id, Json::Null)?;
                }
            }
            "exit" => return Ok(false),
            "textDocument/didOpen" => {
                self.did_open(&params);
                if let Some(uri) = params
                    .get("textDocument")
                    .and_then(|td| td.get("uri"))
                    .and_then(Json::as_str)
                {
                    let uri = uri.to_string();
                    self.publish_diagnostics(writer, &uri)?;
                }
            }
            "textDocument/didChange" => {
                self.did_change(&params);
                if let Some(uri) = params
                    .get("textDocument")
                    .and_then(|td| td.get("uri"))
                    .and_then(Json::as_str)
                {
                    let uri = uri.to_string();
                    self.publish_diagnostics(writer, &uri)?;
                }
            }
            "textDocument/didSave" => {
                if let Some(uri) = params
                    .get("textDocument")
                    .and_then(|td| td.get("uri"))
                    .and_then(Json::as_str)
                {
                    let uri = uri.to_string();
                    if self.docs.contains_key(&uri) {
                        self.publish_diagnostics(writer, &uri)?;
                    }
                }
            }
            "textDocument/didClose" => {
                let uri = params
                    .get("textDocument")
                    .and_then(|td| td.get("uri"))
                    .and_then(Json::as_str)
                    .map(str::to_string);
                if let Some(uri) = uri {
                    self.docs.remove(&uri);
                    let params = Json::obj(vec![
                        ("uri", Json::Str(uri)),
                        ("diagnostics", Json::Arr(Vec::new())),
                    ]);
                    send_notification(writer, "textDocument/publishDiagnostics", params)?;
                }
            }
            "textDocument/formatting" => {
                if let Some(id) = id {
                    let result = params
                        .get("textDocument")
                        .and_then(|td| td.get("uri"))
                        .and_then(Json::as_str)
                        .and_then(|uri| self.docs.get(uri))
                        .map(|doc| formatting_edits(&doc.text))
                        .unwrap_or_else(|| Json::Arr(Vec::new()));
                    send_response(writer, id, result)?;
                }
            }
            "textDocument/completion" => {
                if let Some(id) = id {
                    let mut result = Json::Arr(Vec::new());
                    if let Some(uri) = params
                        .get("textDocument")
                        .and_then(|td| td.get("uri"))
                        .and_then(Json::as_str)
                    {
                        if let Some(doc) = self.docs.get(uri) {
                            let line = params
                                .get("position")
                                .and_then(|p| p.get("line"))
                                .and_then(Json::as_i64)
                                .unwrap_or(0)
                                .max(0) as usize;
                            let character = params
                                .get("position")
                                .and_then(|p| p.get("character"))
                                .and_then(Json::as_i64)
                                .unwrap_or(0)
                                .max(0) as usize;
                            result = completion_list(&doc.text, line, character);
                        }
                    }
                    send_response(writer, id, result)?;
                }
            }
            "textDocument/hover" => {
                if let Some(id) = id {
                    let mut result = Json::Null;
                    if let Some(uri) = params
                        .get("textDocument")
                        .and_then(|td| td.get("uri"))
                        .and_then(Json::as_str)
                    {
                        if let Some(doc) = self.docs.get(uri) {
                            let line = params
                                .get("position")
                                .and_then(|p| p.get("line"))
                                .and_then(Json::as_i64)
                                .unwrap_or(0)
                                .max(0) as usize;
                            let character = params
                                .get("position")
                                .and_then(|p| p.get("character"))
                                .and_then(Json::as_i64)
                                .unwrap_or(0)
                                .max(0) as usize;
                            result = hover_for(&doc.text, line, character);
                        }
                    }
                    send_response(writer, id, result)?;
                }
            }
            "textDocument/definition" => {
                if let Some(id) = id {
                    let mut result = Json::Null;
                    if let Some(uri) = params
                        .get("textDocument")
                        .and_then(|td| td.get("uri"))
                        .and_then(Json::as_str)
                    {
                        if let Some(doc) = self.docs.get(uri) {
                            let line = params
                                .get("position")
                                .and_then(|p| p.get("line"))
                                .and_then(Json::as_i64)
                                .unwrap_or(0)
                                .max(0) as usize;
                            let character = params
                                .get("position")
                                .and_then(|p| p.get("character"))
                                .and_then(Json::as_i64)
                                .unwrap_or(0)
                                .max(0) as usize;
                            result = definition_for(uri, &doc.text, line, character);
                        }
                    }
                    send_response(writer, id, result)?;
                }
            }
            "textDocument/documentSymbol" => {
                if let Some(id) = id {
                    let result = params
                        .get("textDocument")
                        .and_then(|td| td.get("uri"))
                        .and_then(Json::as_str)
                        .and_then(|uri| self.docs.get(uri))
                        .map(|doc| document_symbols(&doc.text))
                        .unwrap_or_else(|| Json::Arr(Vec::new()));
                    send_response(writer, id, result)?;
                }
            }
            "textDocument/references" => {
                if let Some(id) = id {
                    let mut result = Json::Arr(Vec::new());
                    if let Some(uri) = params
                        .get("textDocument")
                        .and_then(|td| td.get("uri"))
                        .and_then(Json::as_str)
                    {
                        if let Some(doc) = self.docs.get(uri) {
                            let line = params
                                .get("position")
                                .and_then(|p| p.get("line"))
                                .and_then(Json::as_i64)
                                .unwrap_or(0)
                                .max(0) as usize;
                            let character = params
                                .get("position")
                                .and_then(|p| p.get("character"))
                                .and_then(Json::as_i64)
                                .unwrap_or(0)
                                .max(0) as usize;
                            let include_declaration = params
                                .get("context")
                                .and_then(|c| c.get("includeDeclaration"))
                                .and_then(|v| match v {
                                    Json::Bool(b) => Some(*b),
                                    _ => None,
                                })
                                .unwrap_or(true);
                            result = find_references(
                                uri,
                                &doc.text,
                                line,
                                character,
                                include_declaration,
                            );
                        }
                    }
                    send_response(writer, id, result)?;
                }
            }
            _ => {
                if let Some(id) = id {
                    send_error(writer, id, -32601, format!("method not found: {}", method))?;
                }
            }
        }
        Ok(true)
    }
}

fn serve<R: BufRead, W: Write>(reader: &mut R, writer: &mut W) -> Result<i32, String> {
    let mut server = Server::new();
    loop {
        let Some(body) = read_message(reader)? else {
            break;
        };
        let message = parse_json(&body)?;
        if !server.handle(message, writer)? {
            break;
        }
    }
    Ok(if server.shutdown_requested { 0 } else { 1 })
}

/// Run the `ram lsp` stdio server. Returns the process exit code.
pub fn run() -> Result<i32, String> {
    let stdin = io::stdin();
    let stdout = io::stdout();
    let mut reader = io::BufReader::new(stdin.lock());
    let mut writer = stdout.lock();
    serve(&mut reader, &mut writer)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn json_roundtrips_unicode_and_escapes() {
        let src = r#"{"jsonrpc":"2.0","id":7,"params":{"text":"नमस्ते\n\"x\"\u263a","arr":[true,null,-2.5]}}"#;
        let j = parse_json(src).unwrap();
        assert_eq!(j.get("id").and_then(Json::as_i64), Some(7));
        let text = j
            .get("params")
            .and_then(|p| p.get("text"))
            .and_then(Json::as_str)
            .unwrap();
        assert_eq!(text, "नमस्ते\n\"x\"☺");
        let dumped = j.stringify();
        assert_eq!(parse_json(&dumped).unwrap(), j);
    }

    #[test]
    fn uri_and_position_helpers_handle_utf16() {
        assert_eq!(
            uri_to_path("file:///tmp/a%20b.ram"),
            Some(PathBuf::from("/tmp/a b.ram"))
        );
        let text = "a\nनमस्ते x";
        assert_eq!(offset_from_position(text, 1, 6), text.len() - 2);
        assert_eq!(end_position("a\nbc"), (1, 2));
    }

    #[test]
    fn diagnostics_parse_checker_and_linter_positions() {
        let d = parse_diagnostic("/tmp/x.ram:4:9: bad thing", "/tmp/x.ram");
        assert_eq!(d.line, 4);
        assert_eq!(d.col, Some(9));
        assert_eq!(d.message, "bad thing");
        let d2 = parse_diagnostic("12: duplicate function `f`", "/tmp/x.ram");
        assert_eq!(d2.line, 12);
        assert_eq!(d2.col, None);
        assert_eq!(d2.message, "duplicate function `f`");
    }
}
