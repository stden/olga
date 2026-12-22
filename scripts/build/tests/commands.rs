#[path = "../../site-tools/tests/support/postgres.rs"]
mod postgres;

use postgres::TestSchema;
use serde_json::Value;
use std::fs;

const SEED: &str = env!("CARGO_BIN_EXE_seed-db");
const BUILD: &str = env!("CARGO_BIN_EXE_build-seo");

#[test]
fn seed_builds_a_queryable_catalog_in_the_requested_schema() {
    let dir = tempfile::tempdir().unwrap();
    let db = TestSchema::empty();
    let result = db.command(SEED).current_dir(dir.path()).output().unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    let stdout = String::from_utf8_lossy(&result.stdout);
    assert!(!stdout.contains("postgresql://") && !stdout.contains("postgres://"));
    let report: Value = serde_json::from_slice(&result.stdout).unwrap();
    let counts = &report["counts"];
    let lessons = counts["lessons"].as_u64().unwrap();
    assert!(lessons > 0);
    assert!(counts["searchDocuments"].as_u64().unwrap() >= lessons);
    assert!(counts["faqItems"].as_u64().unwrap() > 0);
    assert!(report["explainQueryPlan"]["lessonsByCategory"][0].is_string());
    for (field, table) in [
        ("lessons", "lessons"),
        ("faqItems", "faq_items"),
        ("searchDocuments", "search_documents"),
    ] {
        assert_eq!(
            counts[field].to_string(),
            db.sql(&format!("SELECT count(*) FROM {table}"))
        );
    }
}

#[test]
fn missing_node_reports_the_failed_catalog_step_and_preserves_the_database() {
    let dir = tempfile::tempdir().unwrap();
    let db = TestSchema::with_catalog();
    db.sql("UPDATE site_meta SET title='previous catalog'");
    for (binary, method) in [(SEED, "refreshCatalog"), (BUILD, "loadSiteFromDb")] {
        let result = db
            .command(binary)
            .env("PATH", dir.path())
            .env("BUILD_DATE", "2028-02-29")
            .output()
            .unwrap();
        let error = String::from_utf8_lossy(&result.stderr);
        assert!(!result.status.success());
        assert!(
            error.contains(&format!("MCP catalog.{method} failed")),
            "{error}"
        );
        assert!(error.contains("starting \"node\""), "{error}");
        assert!(result.stdout.is_empty());
        assert_eq!(db.sql("SELECT title FROM site_meta"), "previous catalog");
    }
}

#[test]
fn failed_refresh_preserves_the_previous_search_index_and_reports_no_success() {
    let db = TestSchema::empty();
    assert!(db.command(SEED).output().unwrap().status.success());
    let previous = db.sql("SELECT count(*) FROM search_documents");
    assert_ne!(previous, "0");
    // A NOT VALID constraint leaves existing rows intact but rejects new ones.
    db.sql("ALTER TABLE search_documents ADD CONSTRAINT block_refresh CHECK (false) NOT VALID");
    let result = db.command(SEED).output().unwrap();
    let error = String::from_utf8_lossy(&result.stderr);
    assert!(!result.status.success());
    assert!(
        error.contains("MCP catalog.refreshCatalog failed"),
        "{error}"
    );
    assert!(result.stdout.is_empty());
    assert_eq!(db.sql("SELECT count(*) FROM search_documents"), previous);
}

#[test]
fn missing_catalog_stops_the_build_without_creating_tables() {
    let db = TestSchema::empty();
    let dir = tempfile::tempdir().unwrap();
    let result = db.command(BUILD).arg(dir.path()).output().unwrap();
    assert!(!result.status.success());
    assert!(String::from_utf8_lossy(&result.stderr).contains("MCP catalog.loadSiteFromDb failed"));
    assert_eq!(db.sql("SELECT to_regclass('site_meta') IS NULL"), "t");
    assert!(!dir.path().join("index.html").exists());
}

#[test]
fn invalid_calendar_date_stops_before_reading_the_catalog() {
    let dir = tempfile::tempdir().unwrap();
    let db = TestSchema::empty();
    let result = db
        .command(BUILD)
        .current_dir(dir.path())
        .env("BUILD_DATE", "2026-02-29")
        .output()
        .unwrap();
    assert!(!result.status.success());
    assert!(String::from_utf8_lossy(&result.stderr).contains("BUILD_DATE must be YYYY-MM-DD"));
}

#[test]
fn public_url_sets_the_domain_everywhere_in_a_separate_directory() {
    let dir = tempfile::tempdir().unwrap();
    let site = dir.path().join("new/site");
    let db = TestSchema::with_catalog();
    let result = db
        .command(BUILD)
        .arg(&site)
        .env("PUBLIC_URL", "https://example.com/")
        .env("BUILD_DATE", "2028-02-29")
        .output()
        .unwrap();
    let error = String::from_utf8_lossy(&result.stderr);
    assert!(result.status.success(), "{error}");
    let mut pending = vec![site.clone()];
    while let Some(path) = pending.pop() {
        if path.is_dir() {
            pending.extend(fs::read_dir(path).unwrap().map(|e| e.unwrap().path()));
        } else if let Ok(text) = fs::read_to_string(&path) {
            let rest = text.replace("https://olga.hara.center/mcp", "");
            assert!(!rest.contains("http://osancara.com"), "{}", path.display());
        }
    }
    let read = |file: &str| fs::read_to_string(site.join(file)).unwrap();
    for page in ["index.html", "about/index.html"] {
        assert!(
            read(page).contains("<strong>example.com</strong>"),
            "{page}"
        );
        assert!(read(page).contains("rel=\"canonical\" href=\"https://example.com/"));
    }
    assert!(read("robots.txt").contains("Sitemap: https://example.com/sitemap.xml"));
    assert!(read("llms.txt").contains("Remote MCP: https://olga.hara.center/mcp"));
    assert!(site.join("assets/sunset-hero-1440.webp").is_file());
}

#[test]
fn another_domain_cannot_overwrite_the_committed_site() {
    let db = TestSchema::empty();
    let result = db
        .command(BUILD)
        .env("PUBLIC_URL", "https://example.com")
        .output()
        .unwrap();
    assert!(!result.status.success());
    assert!(String::from_utf8_lossy(&result.stderr).contains("separate directory"));
}

#[test]
fn edited_database_drives_html_metadata_and_client_without_shipping_sources() {
    let dir = tempfile::tempdir().unwrap();
    let db = TestSchema::with_catalog();
    let site = dir.path().join("site");
    db.sql(
        "
        UPDATE site_meta SET telegram_url='https://t.me/ExampleContact', author_name='Ada (Test)';
        UPDATE articles SET title='New & <title>' WHERE sort_order=0;
        UPDATE site_copy SET value='Welcome & <tag>' WHERE section='home' AND key='heroAlt';
        UPDATE site_copy SET value='Example navigation' WHERE section='components' AND key='home';
    ",
    );
    let result = db.command(BUILD).arg(&site).output().unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    let read = |file: &str| fs::read_to_string(site.join(file)).unwrap();
    assert!(read("index.html").contains("Welcome &amp; &lt;tag&gt;"));
    assert!(read("about/index.html").contains("Example navigation"));
    assert!(read("articles/index.html").contains("New &amp; &lt;title>"));
    for file in [
        "index.html",
        "contact-config.js",
        "humans.txt",
        ".well-known/mcp/server-card.json",
        "llms-full.txt",
        "faq/index.html",
    ] {
        assert!(read(file).contains("ExampleContact"), "{file}");
    }
    assert!(read("about/index.html").contains("Ada Test"));
    for file in [
        "data/catalog.sql",
        "scripts/telegram-bot-rs/schema.sql",
        "data/articles.json",
        "data/site-pages.json",
        "mcp-server/db.mjs",
        "mcp-server/site.sql",
        "app.js",
        "tools.js",
    ] {
        assert!(!site.join(file).exists(), "{file}");
    }
}

#[test]
fn invalid_catalog_edits_stop_the_build_before_writing_any_files() {
    for (edit, expected) in [
        (
            "DELETE FROM site_sections WHERE name='publications'",
            "array of publications",
        ),
        (
            "UPDATE articles SET slug='../about' WHERE sort_order=0",
            "invalid or missing slug for Article",
        ),
        (
            r#"UPDATE lesson_guides SET extra_initiations_json='["missing-initiation"]'"#,
            r#"Unknown initiation "missing-initiation""#,
        ),
        (
            "DELETE FROM site_copy WHERE section='home' AND key='heroAlt'",
            "undefined value",
        ),
        (
            "DELETE FROM site_copy WHERE section='client' AND key='question1Prompt'",
            "Missing client text: question1Prompt",
        ),
        (
            "UPDATE extra_course_lessons SET slug=(SELECT slug FROM lessons WHERE lesson_index=0)
             WHERE lesson_number=1",
            "duplicate page path: lessons/",
        ),
        (
            "DELETE FROM site_copy WHERE section='components'",
            "Page.svelte",
        ),
        (
            "INSERT INTO courses VALUES ('bad_slug', 9, '', '', '', '', '', '')",
            "invalid or missing slug for Course",
        ),
        (
            r#"UPDATE course_extras SET payload_json='{"items":5}' WHERE course_slug='zoom_meetings'"#,
            "llms-full.txt",
        ),
    ] {
        let db = TestSchema::with_catalog();
        db.sql(edit);
        let dir = tempfile::tempdir().unwrap();
        let index = dir.path().join("index.html");
        fs::write(&index, "existing homepage").unwrap();
        let result = db.command(BUILD).arg(dir.path()).output().unwrap();
        let error = String::from_utf8_lossy(&result.stderr);
        assert!(!result.status.success(), "{edit}");
        assert!(error.contains(expected), "{edit}: {error}");
        assert!(result.stdout.is_empty(), "{edit}");
        assert_eq!(fs::read_to_string(index).unwrap(), "existing homepage");
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1, "{edit}");
    }
}

#[test]
fn output_conflicts_stop_the_build_without_a_success_report_or_manifest() {
    let db = TestSchema::with_catalog();
    for path in ["assets", "lessons", ".well-known", "data"] {
        let dir = tempfile::tempdir().unwrap();
        let target = dir.path().join(path);
        fs::write(&target, "keep").unwrap();
        let result = db.command(BUILD).arg(dir.path()).output().unwrap();
        let error = String::from_utf8_lossy(&result.stderr);
        assert!(!result.status.success(), "{path}");
        assert!(result.stdout.is_empty(), "{path}");
        assert!(error.contains("unsafe output path"), "{error}");
        assert!(error.contains(target.to_str().unwrap()), "{error}");
        assert_eq!(fs::read_to_string(target).unwrap(), "keep");
        assert!(!dir.path().join("data/generated-pages.json").exists());
    }
}

#[test]
fn a_failed_renderer_or_minifier_stops_the_build_before_the_first_write() {
    let tools = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/failing-node");
    let path = std::env::var("PATH").unwrap();
    let db = TestSchema::with_catalog();
    for (failure, reason) in [
        ("svelte", "rendering Svelte components"),
        ("terser", "terser"),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let result = db
            .command(BUILD)
            .arg(dir.path())
            .env("PATH", format!("{tools}:{path}"))
            .env("REAL_PATH", &path)
            .env("FAIL", failure)
            .output()
            .unwrap();
        let error = String::from_utf8_lossy(&result.stderr);
        assert!(!result.status.success(), "{failure}");
        assert!(error.contains(reason), "{failure}: {error}");
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 0);
    }
}
