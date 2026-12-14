//! Zero-dependency RFC 8259 JSON DOM parser, serializer, and external-content loader.
//!
//! Used across `kr-game` and `kr-ui` (both native and `wasm32`) so external JSON configs
//! under `content/` load without adding `serde_json` / proc-macro compile overhead or
//! invalidating the Cargo lock cache. On native targets, files under `KR_CONTENT_DIR` or
//! `./content/` override the compile-time embedded defaults automatically.

use std::fmt::Write as _;

use crate::models::escape_json;

/// Order-preserving RFC 8259 JSON value.
#[derive(Debug, Clone, PartialEq)]
pub enum JsonValue {
    Null,
    Bool(bool),
    Number(f64),
    Str(String),
    Array(Vec<JsonValue>),
    Object(Vec<(String, JsonValue)>),
}

impl JsonValue {
    /// Parses a complete UTF-8 JSON document into a [`JsonValue`].
    pub fn parse(input: &str) -> Result<Self, String> {
        let mut p = Parser::new(input);
        let val = p.parse_value()?;
        p.skip_ws();
        if p.pos < p.bytes.len() {
            return Err(p.err("trailing characters after JSON value"));
        }
        Ok(val)
    }

    /// Serializes this value into compact valid JSON.
    pub fn to_json_string(&self) -> String {
        let mut out = String::new();
        self.write_compact(&mut out);
        out
    }

    fn write_compact(&self, out: &mut String) {
        match self {
            Self::Null => out.push_str("null"),
            Self::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
            Self::Number(n) => {
                if !n.is_finite() {
                    out.push_str("null");
                } else if n.fract() == 0.0 && *n >= (i64::MIN as f64) && *n <= (i64::MAX as f64) {
                    let _ = write!(out, "{}", *n as i64);
                } else {
                    let _ = write!(out, "{n}");
                }
            }
            Self::Str(s) => {
                out.push('"');
                out.push_str(&escape_json(s));
                out.push('"');
            }
            Self::Array(items) => {
                out.push('[');
                for (i, item) in items.iter().enumerate() {
                    if i > 0 {
                        out.push(',');
                    }
                    item.write_compact(out);
                }
                out.push(']');
            }
            Self::Object(entries) => {
                out.push('{');
                for (i, (k, v)) in entries.iter().enumerate() {
                    if i > 0 {
                        out.push(',');
                    }
                    out.push('"');
                    out.push_str(&escape_json(k));
                    out.push_str("\":");
                    v.write_compact(out);
                }
                out.push('}');
            }
        }
    }

    #[inline]
    pub fn is_null(&self) -> bool {
        matches!(self, Self::Null)
    }

    #[inline]
    pub fn as_bool(&self) -> Option<bool> {
        match self {
            Self::Bool(b) => Some(*b),
            _ => None,
        }
    }

    #[inline]
    pub fn as_f64(&self) -> Option<f64> {
        match self {
            Self::Number(n) => Some(*n),
            _ => None,
        }
    }

    #[inline]
    pub fn as_f32(&self) -> Option<f32> {
        self.as_f64().map(|n| n as f32)
    }

    #[inline]
    pub fn as_i64(&self) -> Option<i64> {
        self.as_f64().map(|n| n as i64)
    }

    #[inline]
    pub fn as_i32(&self) -> Option<i32> {
        self.as_i64().map(|n| n as i32)
    }

    #[inline]
    pub fn as_i16(&self) -> Option<i16> {
        self.as_i64().map(|n| n as i16)
    }

    #[inline]
    pub fn as_u32(&self) -> Option<u32> {
        self.as_i64().and_then(|n| u32::try_from(n).ok())
    }

    #[inline]
    pub fn as_u8(&self) -> Option<u8> {
        self.as_i64().and_then(|n| u8::try_from(n).ok())
    }

    #[inline]
    pub fn as_str(&self) -> Option<&str> {
        match self {
            Self::Str(s) => Some(s.as_str()),
            _ => None,
        }
    }

    #[inline]
    pub fn as_array(&self) -> Option<&[JsonValue]> {
        match self {
            Self::Array(a) => Some(a.as_slice()),
            _ => None,
        }
    }

    #[inline]
    pub fn as_object(&self) -> Option<&[(String, JsonValue)]> {
        match self {
            Self::Object(o) => Some(o.as_slice()),
            _ => None,
        }
    }

    #[inline]
    pub fn get(&self, key: &str) -> Option<&JsonValue> {
        self.as_object()?
            .iter()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v)
    }

    #[inline]
    pub fn get_str(&self, key: &str) -> Option<&str> {
        self.get(key)?.as_str()
    }

    #[inline]
    pub fn get_bool(&self, key: &str) -> Option<bool> {
        self.get(key)?.as_bool()
    }

    #[inline]
    pub fn get_f32(&self, key: &str) -> Option<f32> {
        self.get(key)?.as_f32()
    }

    #[inline]
    pub fn get_i64(&self, key: &str) -> Option<i64> {
        self.get(key)?.as_i64()
    }

    #[inline]
    pub fn get_i32(&self, key: &str) -> Option<i32> {
        self.get(key)?.as_i32()
    }

    #[inline]
    pub fn get_i16(&self, key: &str) -> Option<i16> {
        self.get(key)?.as_i16()
    }

    #[inline]
    pub fn get_u32(&self, key: &str) -> Option<u32> {
        self.get(key)?.as_u32()
    }

    #[inline]
    pub fn get_u8(&self, key: &str) -> Option<u8> {
        self.get(key)?.as_u8()
    }

    #[inline]
    pub fn get_array(&self, key: &str) -> Option<&[JsonValue]> {
        self.get(key)?.as_array()
    }

    #[inline]
    pub fn get_object(&self, key: &str) -> Option<&[(String, JsonValue)]> {
        self.get(key)?.as_object()
    }

    pub fn as_f32_array<const N: usize>(&self) -> Option<[f32; N]> {
        let arr = self.as_array()?;
        if arr.len() != N {
            return None;
        }
        let mut out = [0.0f32; N];
        for (i, item) in arr.iter().enumerate() {
            out[i] = item.as_f32()?;
        }
        Some(out)
    }

    pub fn as_i32_array<const N: usize>(&self) -> Option<[i32; N]> {
        let arr = self.as_array()?;
        if arr.len() != N {
            return None;
        }
        let mut out = [0i32; N];
        for (i, item) in arr.iter().enumerate() {
            out[i] = item.as_i32()?;
        }
        Some(out)
    }

    pub fn as_string_vec(&self) -> Vec<String> {
        self.as_array()
            .map(|a| {
                a.iter()
                    .filter_map(|v| v.as_str().map(str::to_string))
                    .collect()
            })
            .unwrap_or_default()
    }

    pub fn as_u32_vec(&self) -> Vec<u32> {
        self.as_array()
            .map(|a| a.iter().filter_map(JsonValue::as_u32).collect())
            .unwrap_or_default()
    }

    /// Numeric array as `f32` (JSON numbers are `f64`; non-finite values are dropped).
    pub fn as_f32_vec(&self) -> Vec<f32> {
        self.as_array()
            .map(|a| {
                a.iter()
                    .filter_map(|v| v.as_f64().map(|f| f as f32))
                    .filter(|f| f.is_finite())
                    .collect()
            })
            .unwrap_or_default()
    }

    pub fn as_u8_vec(&self) -> Vec<u8> {
        self.as_array()
            .map(|a| a.iter().filter_map(JsonValue::as_u8).collect())
            .unwrap_or_default()
    }
}

struct Parser<'a> {
    src: &'a str,
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> Parser<'a> {
    fn new(src: &'a str) -> Self {
        let mut pos = 0;
        // Skip optional UTF-8 BOM.
        if src.as_bytes().starts_with(&[0xEF, 0xBB, 0xBF]) {
            pos = 3;
        }
        Self {
            src,
            bytes: src.as_bytes(),
            pos,
        }
    }

    fn err(&self, msg: &str) -> String {
        let prefix = &self.src[..self.pos.min(self.src.len())];
        let line = prefix.bytes().filter(|&b| b == b'\n').count() + 1;
        let col = prefix
            .rfind('\n')
            .map(|idx| self.pos - idx)
            .unwrap_or(self.pos + 1);
        format!("JSON parse error at line {line}, col {col}: {msg}")
    }

    fn skip_ws(&mut self) {
        while self.pos < self.bytes.len() {
            match self.bytes[self.pos] {
                b' ' | b'\t' | b'\r' | b'\n' => self.pos += 1,
                _ => break,
            }
        }
    }

    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.pos).copied()
    }

    fn parse_value(&mut self) -> Result<JsonValue, String> {
        self.skip_ws();
        let b = self.peek().ok_or_else(|| self.err("unexpected EOF"))?;
        match b {
            b'"' => self.parse_string().map(JsonValue::Str),
            b'{' => self.parse_object(),
            b'[' => self.parse_array(),
            b't' => self.parse_literal(b"true", JsonValue::Bool(true)),
            b'f' => self.parse_literal(b"false", JsonValue::Bool(false)),
            b'n' => self.parse_literal(b"null", JsonValue::Null),
            b'-' | b'0'..=b'9' => self.parse_number(),
            _ => Err(self.err(&format!("unexpected byte 0x{b:02x}"))),
        }
    }

    fn parse_literal(&mut self, lit: &[u8], val: JsonValue) -> Result<JsonValue, String> {
        if self.bytes[self.pos..].starts_with(lit) {
            self.pos += lit.len();
            Ok(val)
        } else {
            Err(self.err("invalid literal"))
        }
    }

    fn parse_number(&mut self) -> Result<JsonValue, String> {
        let start = self.pos;
        if self.peek() == Some(b'-') {
            self.pos += 1;
        }
        match self.peek() {
            Some(b'0') => self.pos += 1,
            Some(b'1'..=b'9') => {
                while matches!(self.peek(), Some(b'0'..=b'9')) {
                    self.pos += 1;
                }
            }
            _ => return Err(self.err("invalid number")),
        }
        if self.peek() == Some(b'.') {
            self.pos += 1;
            if !matches!(self.peek(), Some(b'0'..=b'9')) {
                return Err(self.err("expected digit after decimal point"));
            }
            while matches!(self.peek(), Some(b'0'..=b'9')) {
                self.pos += 1;
            }
        }
        if matches!(self.peek(), Some(b'e' | b'E')) {
            self.pos += 1;
            if matches!(self.peek(), Some(b'+' | b'-')) {
                self.pos += 1;
            }
            if !matches!(self.peek(), Some(b'0'..=b'9')) {
                return Err(self.err("expected exponent digits"));
            }
            while matches!(self.peek(), Some(b'0'..=b'9')) {
                self.pos += 1;
            }
        }
        let slice = &self.src[start..self.pos];
        let num = slice
            .parse::<f64>()
            .map_err(|_| self.err("invalid float literal"))?;
        Ok(JsonValue::Number(num))
    }

    fn parse_string(&mut self) -> Result<String, String> {
        if self.peek() != Some(b'"') {
            return Err(self.err("expected '\"'"));
        }
        self.pos += 1;
        let mut out = String::new();
        let mut seg_start = self.pos;

        while self.pos < self.bytes.len() {
            let b = self.bytes[self.pos];
            if b == b'"' {
                out.push_str(&self.src[seg_start..self.pos]);
                self.pos += 1;
                return Ok(out);
            }
            if b == b'\\' {
                out.push_str(&self.src[seg_start..self.pos]);
                self.pos += 1;
                let esc = self
                    .peek()
                    .ok_or_else(|| self.err("unterminated string escape"))?;
                self.pos += 1;
                match esc {
                    b'"' => out.push('"'),
                    b'\\' => out.push('\\'),
                    b'/' => out.push('/'),
                    b'b' => out.push('\u{0008}'),
                    b'f' => out.push('\u{000C}'),
                    b'n' => out.push('\n'),
                    b'r' => out.push('\r'),
                    b't' => out.push('\t'),
                    b'u' => {
                        let code = self.parse_hex4()?;
                        if (0xD800..=0xDBFF).contains(&code) {
                            // High surrogate: consume `\uXXXX` low surrogate pair.
                            if !self.bytes[self.pos..].starts_with(b"\\u") {
                                return Err(self.err("missing low surrogate escape"));
                            }
                            self.pos += 2;
                            let low = self.parse_hex4()?;
                            if !(0xDC00..=0xDFFF).contains(&low) {
                                return Err(self.err("invalid low surrogate"));
                            }
                            let cp = 0x10000
                                + (((code as u32 - 0xD800) << 10) | (low as u32 - 0xDC00));
                            let ch = char::from_u32(cp)
                                .ok_or_else(|| self.err("invalid surrogate codepoint"))?;
                            out.push(ch);
                        } else {
                            let ch = char::from_u32(code as u32)
                                .ok_or_else(|| self.err("invalid unicode scalar"))?;
                            out.push(ch);
                        }
                    }
                    _ => return Err(self.err("unknown escape sequence")),
                }
                seg_start = self.pos;
                continue;
            }
            if b < 0x20 {
                return Err(self.err("unescaped control character in string"));
            }
            self.pos += 1;
        }
        Err(self.err("unterminated string"))
    }

    fn parse_hex4(&mut self) -> Result<u16, String> {
        if self.pos + 4 > self.bytes.len() {
            return Err(self.err("truncated \\uXXXX escape"));
        }
        let hex = &self.src[self.pos..self.pos + 4];
        self.pos += 4;
        u16::from_str_radix(hex, 16).map_err(|_| self.err("invalid hex in \\uXXXX"))
    }

    fn parse_array(&mut self) -> Result<JsonValue, String> {
        self.pos += 1; // '['
        let mut items = Vec::new();
        self.skip_ws();
        if self.peek() == Some(b']') {
            self.pos += 1;
            return Ok(JsonValue::Array(items));
        }
        loop {
            items.push(self.parse_value()?);
            self.skip_ws();
            match self.peek() {
                Some(b',') => self.pos += 1,
                Some(b']') => {
                    self.pos += 1;
                    return Ok(JsonValue::Array(items));
                }
                _ => return Err(self.err("expected ',' or ']' in array")),
            }
        }
    }

    fn parse_object(&mut self) -> Result<JsonValue, String> {
        self.pos += 1; // '{'
        let mut entries = Vec::new();
        self.skip_ws();
        if self.peek() == Some(b'}') {
            self.pos += 1;
            return Ok(JsonValue::Object(entries));
        }
        loop {
            self.skip_ws();
            let key = self.parse_string()?;
            self.skip_ws();
            if self.peek() != Some(b':') {
                return Err(self.err("expected ':' after object key"));
            }
            self.pos += 1;
            let val = self.parse_value()?;
            entries.push((key, val));
            self.skip_ws();
            match self.peek() {
                Some(b',') => self.pos += 1,
                Some(b'}') => {
                    self.pos += 1;
                    return Ok(JsonValue::Object(entries));
                }
                _ => return Err(self.err("expected ',' or '}' in object")),
            }
        }
    }
}

/// Resolves an external `content/` override directory on native targets (`KR_CONTENT_DIR`,
/// `./content`, or adjacent to the executable). Always returns `None` on `wasm32`.
///
/// When `KR_CONTENT_DIR` is set it is authoritative: if it does not point at a directory the
/// embedded content is used (with a one-time warning) instead of silently falling back to whatever
/// `./content` the working directory happens to hold, which on the blue-green host is a stale
/// checkout that used to override every content change.
#[cfg(not(target_arch = "wasm32"))]
pub fn external_content_root() -> Option<std::path::PathBuf> {
    use std::path::PathBuf;
    if let Some(dir) = std::env::var_os("KR_CONTENT_DIR").filter(|d| !d.is_empty()) {
        let p = PathBuf::from(dir);
        if p.is_dir() {
            return Some(p);
        }
        static WARNED: std::sync::Once = std::sync::Once::new();
        WARNED.call_once(|| {
            eprintln!(
                "[content] KR_CONTENT_DIR={} is not a directory; using embedded content",
                p.display()
            );
        });
        return None;
    }
    let cwd = PathBuf::from("content");
    if cwd.is_dir() {
        return Some(cwd);
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            for cand in [
                dir.join("content"),
                dir.join("../Resources/content"),
                dir.join("../../content"),
                dir.join("../../../content"),
            ] {
                if cand.is_dir() {
                    return Some(cand);
                }
            }
        }
    }
    None
}

/// Reads an external content text file from disk if present on native targets, otherwise
/// returns `embedded_default`.
pub fn load_content_text(rel_path: &str, embedded_default: &'static str) -> String {
    #[cfg(not(target_arch = "wasm32"))]
    {
        if let Some(root) = external_content_root() {
            let clean = rel_path.trim_start_matches('/');
            if !clean.contains("..") {
                let p = root.join(clean);
                if let Ok(txt) = std::fs::read_to_string(&p) {
                    if !txt.trim().is_empty() {
                        return txt;
                    }
                }
            }
        }
    }
    #[cfg(target_arch = "wasm32")]
    let _ = rel_path;
    embedded_default.to_string()
}

/// Loads and parses a JSON content file, preferring external `content/<rel_path>` on native
/// targets and falling back cleanly to `embedded_default` (which always works on WASM & bundled apps).
pub fn load_content_json(rel_path: &str, embedded_default: &'static str) -> Result<JsonValue, String> {
    #[cfg(not(target_arch = "wasm32"))]
    {
        if let Some(root) = external_content_root() {
            let clean = rel_path.trim_start_matches('/');
            if !clean.contains("..") {
                let p = root.join(clean);
                if let Ok(txt) = std::fs::read_to_string(&p) {
                    if let Ok(val) = JsonValue::parse(&txt) {
                        return Ok(val);
                    }
                }
            }
        }
    }
    #[cfg(target_arch = "wasm32")]
    let _ = rel_path;
    JsonValue::parse(embedded_default)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_nested_json_unicode_and_roundtrips() {
        let raw = r#"{"ok":true,"n":-42.5,"cn":"皮蛋\n第1话","emoji":"\uD83C\uDFC1","arr":[1,null,"x\"y"]}"#;
        let v = JsonValue::parse(raw).expect("parse");
        assert_eq!(v.get_bool("ok"), Some(true));
        assert_eq!(v.get_f32("n"), Some(-42.5));
        assert_eq!(v.get_str("cn"), Some("皮蛋\n第1话"));
        assert_eq!(v.get_str("emoji"), Some("🏁"));
        assert_eq!(v.get_array("arr").unwrap().len(), 3);
        let rt = JsonValue::parse(&v.to_json_string()).expect("roundtrip");
        assert_eq!(rt, v);
    }
}
