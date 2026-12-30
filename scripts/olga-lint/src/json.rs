use memchr::memchr2;
use std::collections::BTreeMap;

#[derive(Debug, Clone, PartialEq)]
pub enum JsonValue {
    Null,
    Bool(bool),
    Number(String),
    String(String),
    Array(Vec<JsonValue>),
    Object(BTreeMap<String, JsonValue>),
}

impl JsonValue {
    pub fn as_str(&self) -> Option<&str> {
        match self {
            Self::String(s) => Some(s.as_str()),
            _ => None,
        }
    }

    pub fn as_array(&self) -> Option<&[JsonValue]> {
        match self {
            Self::Array(arr) => Some(arr.as_slice()),
            _ => None,
        }
    }

    pub fn as_object(&self) -> Option<&BTreeMap<String, JsonValue>> {
        match self {
            Self::Object(obj) => Some(obj),
            _ => None,
        }
    }

    pub fn get(&self, key: &str) -> Option<&JsonValue> {
        self.as_object().and_then(|obj| obj.get(key))
    }

    pub fn collect_objects_with_type<'a>(
        &'a self,
        target_type: &str,
        out: &mut Vec<&'a BTreeMap<String, JsonValue>>,
    ) {
        match self {
            Self::Object(obj) => {
                if let Some(ty) = obj.get("@type") {
                    let matched = match ty {
                        Self::String(s) => s == target_type,
                        Self::Array(arr) => arr.iter().any(|v| v.as_str() == Some(target_type)),
                        _ => false,
                    };
                    if matched {
                        out.push(obj);
                    }
                }
                for val in obj.values() {
                    val.collect_objects_with_type(target_type, out);
                }
            }
            Self::Array(arr) => {
                for item in arr {
                    item.collect_objects_with_type(target_type, out);
                }
            }
            _ => {}
        }
    }

    pub fn has_type(&self, target_type: &str) -> bool {
        let mut found = Vec::new();
        self.collect_objects_with_type(target_type, &mut found);
        !found.is_empty()
    }
}

struct Parser<'a> {
    input: &'a str,
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> Parser<'a> {
    fn new(input: &'a str) -> Self {
        Self {
            input,
            bytes: input.as_bytes(),
            pos: 0,
        }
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
        let ch = self
            .peek()
            .ok_or_else(|| "Unexpected end of JSON input".to_string())?;
        match ch {
            b'{' => self.parse_object(),
            b'[' => self.parse_array(),
            b'"' => self.parse_string().map(JsonValue::String),
            b't' => self.expect_lit(b"true", JsonValue::Bool(true)),
            b'f' => self.expect_lit(b"false", JsonValue::Bool(false)),
            b'n' => self.expect_lit(b"null", JsonValue::Null),
            b'-' | b'0'..=b'9' => self.parse_number(),
            _ => Err(format!("Unexpected byte 0x{ch:02x} at offset {}", self.pos)),
        }
    }

    fn expect_lit(&mut self, lit: &[u8], val: JsonValue) -> Result<JsonValue, String> {
        if self.bytes[self.pos..].starts_with(lit) {
            self.pos += lit.len();
            Ok(val)
        } else {
            Err(format!("Invalid literal at offset {}", self.pos))
        }
    }

    fn parse_hex4(&mut self) -> Result<u16, String> {
        if self.pos + 4 > self.bytes.len() {
            return Err("Incomplete \\u escape".to_string());
        }
        let s = std::str::from_utf8(&self.bytes[self.pos..self.pos + 4])
            .map_err(|_| "Invalid UTF-8 in \\u escape".to_string())?;
        let val =
            u16::from_str_radix(s, 16).map_err(|_| format!("Invalid hex digits in \\u{s}"))?;
        self.pos += 4;
        Ok(val)
    }

    fn parse_string(&mut self) -> Result<String, String> {
        if self.peek() != Some(b'"') {
            return Err(format!("Expected '\"' at offset {}", self.pos));
        }
        self.pos += 1;
        let mut out = String::new();
        while let Some(run) = memchr2(b'"', b'\\', &self.bytes[self.pos..]) {
            let end = self.pos + run;
            out.push_str(&self.input[self.pos..end]);
            self.pos = end + 1;
            if self.bytes[end] == b'"' {
                return Ok(out);
            }

            let esc = self
                .peek()
                .ok_or_else(|| "Unterminated escape in JSON string".to_string())?;
            self.pos += 1;
            match esc {
                b'"' => out.push('"'),
                b'\\' => out.push('\\'),
                b'/' => out.push('/'),
                b'b' => out.push('\x08'),
                b'f' => out.push('\x0c'),
                b'n' => out.push('\n'),
                b'r' => out.push('\r'),
                b't' => out.push('\t'),
                b'u' => {
                    let code1 = self.parse_hex4()?;
                    if (0xD800..=0xDBFF).contains(&code1) {
                        if self.bytes[self.pos..].starts_with(b"\\u") {
                            self.pos += 2;
                            let code2 = self.parse_hex4()?;
                            if (0xDC00..=0xDFFF).contains(&code2) {
                                let combined = 0x10000
                                    + (((u32::from(code1) - 0xD800) << 10)
                                        | (u32::from(code2) - 0xDC00));
                                out.push(char::from_u32(combined).unwrap_or('\u{FFFD}'));
                            } else {
                                return Err("Invalid low surrogate".to_string());
                            }
                        } else {
                            return Err("Unpaired high surrogate".to_string());
                        }
                    } else if let Some(ch) = char::from_u32(u32::from(code1)) {
                        out.push(ch);
                    } else {
                        return Err("Invalid Unicode codepoint".to_string());
                    }
                }
                _ => return Err(format!("Invalid escape \\{}", esc as char)),
            }
        }
        self.pos = self.bytes.len();
        Err("Unterminated JSON string".to_string())
    }

    fn parse_number(&mut self) -> Result<JsonValue, String> {
        let start = self.pos;
        if self.peek() == Some(b'-') {
            self.pos += 1;
        }
        if !matches!(self.peek(), Some(b'0'..=b'9')) {
            return Err(format!("Invalid JSON number at offset {start}"));
        }
        if self.peek() == Some(b'0') {
            self.pos += 1;
        } else {
            while matches!(self.peek(), Some(b'0'..=b'9')) {
                self.pos += 1;
            }
        }
        if self.peek() == Some(b'.') {
            self.pos += 1;
            if !matches!(self.peek(), Some(b'0'..=b'9')) {
                return Err(format!("Invalid JSON fraction at offset {start}"));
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
                return Err(format!("Invalid JSON exponent at offset {start}"));
            }
            while matches!(self.peek(), Some(b'0'..=b'9')) {
                self.pos += 1;
            }
        }
        Ok(JsonValue::Number(self.input[start..self.pos].to_string()))
    }

    fn parse_array(&mut self) -> Result<JsonValue, String> {
        self.pos += 1;
        self.skip_ws();
        let mut items = Vec::new();
        if self.peek() == Some(b']') {
            self.pos += 1;
            return Ok(JsonValue::Array(items));
        }
        loop {
            items.push(self.parse_value()?);
            self.skip_ws();
            match self.peek() {
                Some(b',') => {
                    self.pos += 1;
                }
                Some(b']') => {
                    self.pos += 1;
                    return Ok(JsonValue::Array(items));
                }
                other => {
                    return Err(format!(
                        "Expected ',' or ']' in array at offset {}, got {:?}",
                        self.pos, other
                    ));
                }
            }
        }
    }

    fn parse_object(&mut self) -> Result<JsonValue, String> {
        self.pos += 1;
        self.skip_ws();
        let mut map = BTreeMap::new();
        if self.peek() == Some(b'}') {
            self.pos += 1;
            return Ok(JsonValue::Object(map));
        }
        loop {
            self.skip_ws();
            let key = self.parse_string()?;
            self.skip_ws();
            if self.peek() != Some(b':') {
                return Err(format!("Expected ':' after key at offset {}", self.pos));
            }
            self.pos += 1;
            let val = self.parse_value()?;
            map.insert(key, val);
            self.skip_ws();
            match self.peek() {
                Some(b',') => {
                    self.pos += 1;
                }
                Some(b'}') => {
                    self.pos += 1;
                    return Ok(JsonValue::Object(map));
                }
                other => {
                    return Err(format!(
                        "Expected ',' or '}}' in object at offset {}, got {:?}",
                        self.pos, other
                    ));
                }
            }
        }
    }
}

pub fn parse_json(input: &str) -> Result<JsonValue, String> {
    let mut parser = Parser::new(input);
    let val = parser.parse_value()?;
    parser.skip_ws();
    if parser.pos != parser.bytes.len() {
        return Err(format!("Trailing characters at offset {}", parser.pos));
    }
    Ok(val)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_nested_json_ld_cyrillic_and_escapes() {
        let raw = r#"{"@context":"https://schema.org","@graph":[{"@type":"Person","name":"Ольга Санкара \u2014 автор","sameAs":["https://t.me/OljCancara"]},{"@type":"FAQPage","mainEntity":[]}]}"#;
        let val = parse_json(raw).expect("valid JSON");
        assert_eq!(
            val.get("@context").and_then(JsonValue::as_str),
            Some("https://schema.org")
        );
        assert!(val.has_type("Person"));
        assert!(val.has_type("FAQPage"));
        assert!(!val.has_type("HowTo"));
    }

    #[test]
    fn reads_long_utf8_runs_around_json_escapes_and_preserves_errors() {
        let text = "Небо💫".repeat(4096);
        let raw = format!(r#""{text}\"\\\u2014{text}\n""#);
        assert_eq!(
            parse_json(&raw).unwrap(),
            JsonValue::String(format!("{text}\"\\—{text}\n"))
        );
        for (tail, expected) in [
            ("", "Unterminated JSON string"),
            ("\\", "Unterminated escape in JSON string"),
            ("\\z", "Invalid escape \\z"),
        ] {
            assert_eq!(
                parse_json(&format!("\"{text}{tail}")).unwrap_err(),
                expected
            );
        }
    }

    #[test]
    fn rejects_invalid_json() {
        let bad_inputs = [
            "",
            "   \t\r\n",
            "@",
            "tru",
            "fals",
            "nul",
            "{bad",
            "{1:2}",
            "{\"a\" 1}",
            "{\"a\":@}",
            "{\"a\":1 \"b\":2}",
            "{\"a\":1",
            "[@]",
            "[1 2]",
            "[1",
            "\"unterminated",
            "\"\\",
            "\"\\x\"",
            "\"\\u12\"",
            "\"\\uabcа\"",
            "\"\\u123g\"",
            "\"\\uD83D\"",
            "\"\\uD83Dxyz\"",
            "\"\\uD83D\\u12\"",
            "\"\\uD83D\\u0041\"",
            "\"\\uDC00\"",
            "-",
            "1.",
            "1.x",
            "1e",
            "1E+",
            "1e-x",
            "{\"a\":1} trailing",
        ];
        for input in bad_inputs {
            assert!(parse_json(input).is_err());
        }
    }

    #[test]
    fn covers_all_json_values_escapes_numbers_and_accessors() {
        let raw = r#" {
            "empty_obj": {},
            "empty_arr": [],
            "bool_t": true,
            "bool_f": false,
            "nil": null,
            "zero": 0,
            "neg": -0.25,
            "int": 42,
            "exp_pos": 1.5e+3,
            "exp_neg": 2E-4,
            "escapes": "\"\\\/\b\f\n\r\t\uD83D\uDE00",
            "multi_type": {"@type": ["Course", "LearningResource", 1]},
            "bad_type": {"@type": 123}
        } "#;
        let val = parse_json(raw).unwrap();
        assert!(val.as_object().is_some());
        assert!(val.as_str().is_none());
        assert!(val.as_array().is_none());

        let nil = val.get("nil").unwrap();
        assert_eq!(nil, &JsonValue::Null);
        assert!(nil.as_object().is_none());
        assert!(nil.get("nope").is_none());

        let arr = val.get("empty_arr").unwrap();
        assert_eq!(arr.as_array().map(|a| a.len()), Some(0));

        let esc = val.get("escapes").and_then(JsonValue::as_str).unwrap();
        assert_eq!(esc, "\"\\/\x08\x0c\n\r\t😀");

        assert!(val.has_type("Course"));
        assert!(val.has_type("LearningResource"));
        assert!(!val.has_type("123"));
    }
}
