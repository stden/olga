// Compile only public templates. The database connection stays in the build
// process, and the subscriber schema is never queried here.
use postgres::{Client, NoTls};
use std::collections::HashMap;
use std::fs;
use std::path::Path;

pub fn compile(
    lookup: impl Fn(&str) -> Option<String>,
    fallback: &Path,
    out: &Path,
) -> Result<(), Box<dyn std::error::Error>> {
    let url = catalog_url(lookup, fallback)?;
    generate(&url, out)
}

pub fn catalog_url(
    lookup: impl Fn(&str) -> Option<String>,
    fallback: &Path,
) -> Result<String, &'static str> {
    ["CATALOG_DATABASE_URL", "DATABASE_URL", "TEST_DATABASE_URL"]
        .into_iter()
        .find_map(lookup)
        .or_else(|| fs::read_to_string(fallback).ok())
        .ok_or("Set CATALOG_DATABASE_URL or DATABASE_URL to the PostgreSQL catalog")
}

pub fn generate(url: &str, out: &Path) -> Result<(), Box<dyn std::error::Error>> {
    let mut db = Client::connect(url.trim(), NoTls)?;
    let rows = db.query(
        "SELECT section, key, value FROM site_copy WHERE section IN ('bot', 'author')
         UNION ALL SELECT 'contact', 'telegramUrl', telegram_url FROM site_meta WHERE id=1",
        &[],
    )?;
    let copy: HashMap<(&str, &str), &str> = rows
        .iter()
        .map(|r| ((r.get(0), r.get(1)), r.get(2)))
        .collect();
    let get = |section: &str, key: &str| {
        copy.get(&(section, key))
            .copied()
            .filter(|s| !s.trim().is_empty())
            .ok_or_else(|| format!("Missing public catalog value {section}.{key}"))
    };
    let telegram_url = get("contact", "telegramUrl")?;
    let genitive = get("author", "genitive")?;
    let first = get("author", "firstName")?;
    let first_genitive = get("author", "firstGenitive")?;
    let first_dative = get("author", "firstDative")?;

    // Identifiers come only from the fixed lists. Debug formatting escapes
    // quotes, newlines and backslashes as Rust string literals.
    let mut source = String::new();
    let mut constant = |key: &str, value: &str| {
        source.push_str(&format!("pub const {key}: &str = {value:?};\n"));
    };
    constant("AUTHOR_TELEGRAM_URL", telegram_url);
    constant("AUTHOR_GENITIVE", genitive);
    constant("AUTHOR_FIRST_GENITIVE", first_genitive);
    constant("AUTHOR_FIRST_DATIVE", first_dative);

    for key in [
        "GUIDE_CAPTION",
        "PDF_MISSING_REPLY",
        "HELP_REPLY",
        "RESET_REPLY",
        "STOP_REPLY",
        "TEST_REPLY",
        "RATE_LIMIT_REPLY",
        "SERIES_STARTED",
        "SERIES_ACTIVE",
        "SERIES_COMPLETED",
        "WARMUP_1",
        "WARMUP_2",
        "WARMUP_3",
        "WARMUP_4",
        "WARMUP_5",
        "WARMUP_6",
        "WARMUP_7",
        "BUTTON_CONTACT",
        "BUTTON_BODY_TEST",
        "BUTTON_COURSES",
        "BUTTON_PAUSE",
        "BUTTON_START_SERIES",
        "BUTTON_GET_GUIDE",
        "BUTTON_SERIES",
        "BUTTON_VISIT_TEST",
    ] {
        let value = get("bot", key)?
            .replace("{telegramUrl}", telegram_url)
            .replace("{genitive}", genitive)
            .replace("{firstName}", first)
            .replace("{firstGenitive}", first_genitive)
            .replace("{firstDative}", first_dative);
        constant(key, &value);
    }
    if fs::read_to_string(out).ok().as_ref() != Some(&source) {
        fs::write(out, source)?;
    }
    Ok(())
}
