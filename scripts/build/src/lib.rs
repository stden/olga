use anyhow::{Context, Result, ensure};
use serde_json::Value;
use site_tools::{re, root};
use std::path::Path;
use std::{env, fs, sync::LazyLock};

pub mod assets;
pub mod corpus;
#[path = "../verified/truncate/cut.rs"]
mod cut;
pub mod home;
pub mod model;
pub mod pages;
pub mod render;
pub mod schema;

/// Origin of the committed pages.
pub const DEFAULT_ORIGIN: &str = "http://osancara.com";
/// The MCP server runs on its own host.
pub const MCP_URL: &str = "https://olga.hara.center/mcp";
pub const HERO: &str = "/assets/sunset-hero-1440.webp";

/// Origin of the site being built, from `PUBLIC_URL`.
pub fn origin() -> &'static str {
    static ORIGIN: LazyLock<String> =
        LazyLock::new(|| parse_origin(env::var("PUBLIC_URL").ok()).unwrap());
    &ORIGIN
}

fn parse_origin(input: Option<String>) -> Result<String> {
    let Some(url) = input.filter(|url| !url.is_empty()) else {
        return Ok(DEFAULT_ORIGIN.to_owned());
    };
    let origin = url.trim_end_matches('/');
    ensure!(
        re!(r"^https?://[a-z0-9.-]+(:[0-9]+)?$").is_match(origin),
        "PUBLIC_URL must be an origin such as https://example.com, got {url:?}"
    );
    Ok(origin.to_owned())
}

pub fn host() -> &'static str {
    origin().split_once("://").expect("validated origin").1
}

pub fn public_url(path: &str) -> String {
    format!("{}{path}", origin())
}

/// Point a hand-written file at `origin`.
pub fn localize(source: &str, origin: &str) -> String {
    source.replace(DEFAULT_ORIGIN, origin)
}

pub fn data(name: &str) -> Result<Value> {
    read_data(&root().join("data").join(format!("{name}.json")))
}

fn read_data(path: &Path) -> Result<Value> {
    let bytes = fs::read(path).with_context(|| format!("reading {}", path.display()))?;
    serde_json::from_slice(&bytes).with_context(|| format!("parsing {}", path.display()))
}

pub fn text(value: &Value) -> &str {
    value.as_str().unwrap_or_default()
}

pub fn list(value: &Value) -> &[Value] {
    value.as_array().map(Vec::as_slice).unwrap_or_default()
}

pub fn truncate(input: &str, limit: usize) -> String {
    if limit == 0 {
        return String::new();
    }
    let clean = input.split_whitespace().collect::<Vec<_>>().join(" ");
    let chars: Vec<_> = clean.chars().collect();
    if chars.len() <= limit {
        return clean;
    }
    if let Some(i) = (70..limit)
        .rev()
        .find(|&i| matches!(chars[i], '.' | '!' | '?') && (i + 1 == limit || chars[i + 1] == ' '))
    {
        return chars[..=i].iter().collect();
    }
    let space = chars[..limit - 1].iter().rposition(|&c| c == ' ');
    let cut = cut::ellipsis_cut(limit, space);
    let prefix = chars[..cut].iter().collect::<String>();
    format!(
        "{}…",
        prefix.trim_end_matches(['.', ',', ';', ':', '—', '–', '-'])
    )
}

pub fn fallback<'a>(value: &'a Value, alt: &'a str) -> &'a str {
    value.as_str().filter(|s| !s.is_empty()).unwrap_or(alt)
}

#[cfg(test)]
mod tests {
    use super::{
        DEFAULT_ORIGIN, MCP_URL, cut::ellipsis_cut, data, localize, parse_origin, read_data,
        truncate,
    };

    #[test]
    fn public_url_accepts_only_an_origin_and_defaults_to_the_main_site() {
        for (input, expected) in [
            (None, DEFAULT_ORIGIN),
            (Some(""), DEFAULT_ORIGIN),
            (Some("https://example.com/"), "https://example.com"),
            (Some("http://localhost:8080"), "http://localhost:8080"),
        ] {
            assert_eq!(parse_origin(input.map(str::to_owned)).unwrap(), expected);
        }
        for bad in [
            "example.com",
            "https://",
            "https://example.com/path",
            "https://a\"b",
        ] {
            let error = parse_origin(Some(bad.to_owned())).unwrap_err();
            assert!(error.to_string().contains("PUBLIC_URL"), "{bad}: {error}");
        }
    }

    #[test]
    fn localized_files_keep_the_address_of_the_mcp_server() {
        let source = format!("{DEFAULT_ORIGIN}/a {MCP_URL}/health");
        assert_eq!(
            localize(&source, "https://example.com"),
            format!("https://example.com/a {MCP_URL}/health")
        );
        assert_eq!(localize(&source, DEFAULT_ORIGIN), source);
    }

    #[test]
    fn reports_the_file_and_distinguishes_read_and_parse_errors() {
        let err = data("missing-build-resource").unwrap_err();
        assert!(err.to_string().starts_with("reading "));
        assert!(err.to_string().ends_with("missing-build-resource.json"));
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("broken.json");
        std::fs::write(&file, "{").unwrap();
        let err = read_data(&file).unwrap_err();
        assert_eq!(err.to_string(), format!("parsing {}", file.display()));
    }

    #[test]
    fn ellipsis_reserves_one_character_and_ignores_invalid_offsets() {
        assert_eq!(ellipsis_cut(0, None), 0);
        assert_eq!(ellipsis_cut(0, Some(usize::MAX)), 0);
        assert_eq!(ellipsis_cut(1, Some(0)), 0);
        for space in [None, Some(9), Some(10), Some(usize::MAX)] {
            assert_eq!(ellipsis_cut(10, space), 9);
        }
    }

    #[test]
    fn ellipsis_threshold_is_strict_even_at_the_largest_limit() {
        let limit = usize::MAX;
        let threshold = limit / 5 * 3;
        assert_eq!(ellipsis_cut(limit, Some(threshold)), limit - 1);
        assert_eq!(ellipsis_cut(limit, Some(threshold + 1)), threshold + 1);
        assert_eq!(ellipsis_cut(limit, Some(limit - 2)), limit - 2);
    }

    #[test]
    fn truncate_counts_characters_and_prefers_late_word_breaks() {
        assert_eq!(truncate("текст", 0), "");
        assert_eq!(truncate("текст", 1), "…");
        assert_eq!(truncate("  раз\n два  ", 7), "раз два");
        assert_eq!(truncate("абвгде жзикл", 10), "абвгде жз…");
        assert_eq!(truncate("абвгдеж зикл", 10), "абвгдеж…");
        let sentence = format!("{}!", "я".repeat(70));
        let text = format!("{sentence} новая строка");
        assert_eq!(truncate(&text, 71), sentence);
        assert_eq!(truncate(&text, 74), sentence);
    }
}
