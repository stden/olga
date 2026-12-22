#[path = "build-seo/output.rs"]
mod output;

use anyhow::{Context, Result, ensure};
use jiff::{Timestamp, civil::Date, tz::TimeZone};
use olga_build::{
    DEFAULT_ORIGIN, HERO, assets, corpus, data, host, localize,
    model::{self, Layouts, Page},
    origin, pages, public_url, render, schema, text,
};
use regex::{Captures, NoExpand, Regex};
use serde_json::{Value, json};
use site_tools::{build_css, catalog::call, digest, entries, fingerprint, re, root};
use std::{
    collections::HashMap,
    env,
    fmt::Write,
    fs,
    path::{Path, PathBuf},
    thread,
};

/// Hand-written public files outside `assets/`.
const STATIC_FILES: [&str; 4] = ["favicon.svg", "registration.css", "robots.txt", "style.css"];

/// Fill a placeholder of the homepage template, which is part of this program.
fn replace(html: &mut String, pattern: &Regex, replacement: &str) {
    assert!(
        pattern.is_match(html),
        "homepage placeholder missing: {pattern}"
    );
    *html = pattern
        .replace(html.as_str(), NoExpand(replacement))
        .into_owned();
}

fn homepage(
    mut html: String,
    site: &Value,
    fragments: &render::Fragments,
    scripts: &assets::Scripts,
) -> String {
    html = localize(&html, origin());
    replace(
        &mut html,
        re!(r"<strong>osancara\.com</strong>"),
        &format!("<strong>{}</strong>", host()),
    );
    let mut aliases: HashMap<&str, Vec<&str>> = HashMap::new();
    for key in ["legacyLessonRedirects", "legacyInitiationRedirects"] {
        if let Some(redirects) = site[key].as_object() {
            for (legacy, canonical) in redirects {
                aliases.entry(text(canonical)).or_default().push(legacy);
            }
        }
    }
    html = re!(r#"\bid="([a-z0-9-]+)"(?: data-legacy-ids="[^"]*")?"#)
        .replace_all(&html, |m: &Captures| match aliases.get(&m[1]) {
            Some(ids) => format!(r#"id="{}" data-legacy-ids="{}""#, &m[1], ids.join(" ")),
            None => m[0].to_owned(),
        })
        .into_owned();
    replace(
        &mut html,
        re!(r#"src="/app\.min\.js(?:\?v=[^"]*)?""#),
        &format!("src=\"{}\"", scripts.app),
    );
    replace(
        &mut html,
        re!(r#"src="/tools\.min\.js(?:\?v=[^"]*)?""#),
        &format!("src=\"{}\"", scripts.tools),
    );
    replace(
        &mut html,
        re!(r#"(?s)<script\s+type="application/ld\+json">.*?</script>"#),
        &format!(
            "<script type=\"application/ld+json\">{}</script>",
            schema::home(site)
        ),
    );
    replace(
        &mut html,
        re!(r"(?s)<a\b[^>]*data-lead-telegram[^>]*>.*?</a>"),
        &fragments.lead,
    );
    for (name, indent, body) in [
        ("guide-cta", "        ", &fragments.guide),
        ("course-reviews", "    ", &fragments.reviews),
    ] {
        let start = format!("<!-- {name}:start -->");
        let end = format!("<!-- {name}:end -->");
        replace(
            &mut html,
            &Regex::new(&format!("(?s){start}.*?{end}")).unwrap(),
            &format!("{start}\n{indent}{body}\n{indent}{end}"),
        );
    }
    html
}

fn sitemap(pages: &[Page], date: &str, title: &str) -> String {
    let mut xml = String::from(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<urlset xmlns=\"http://www.sitemaps.org/schemas/sitemap/0.9\"\n        xmlns:image=\"http://www.google.com/schemas/sitemap-image/1.1\">\n",
    );
    let home = (public_url("/"), ("weekly", "1.0"));
    for (loc, (freq, priority)) in
        std::iter::once(home).chain(pages.iter().map(|p| (p.path.url(), p.kind.sitemap())))
    {
        writeln!(
            xml,
            "  <url>
    <loc>{loc}</loc>
    <lastmod>{date}</lastmod>
    <changefreq>{freq}</changefreq>
    <priority>{priority}</priority>"
        )
        .unwrap();
        if loc == public_url("/") {
            writeln!(
                xml,
                "    <image:image>
      <image:loc>{}</image:loc>
      <image:title>{}</image:title>
    </image:image>",
                public_url(HERO),
                title
                    .replace('&', "&amp;")
                    .replace('<', "&lt;")
                    .replace('>', "&gt;")
            )
            .unwrap();
        }
        xml.push_str("  </url>\n");
    }
    xml.push_str("</urlset>\n");
    xml
}

fn main() -> Result<()> {
    let destination = env::args_os()
        .nth(1)
        .map_or_else(|| root().to_owned(), PathBuf::from);
    check_destination(&destination, origin())?;
    build(root(), &destination, env::var("BUILD_DATE").ok().as_deref())
}

/// The repository root is served as the default site.
fn check_destination(destination: &Path, origin: &str) -> Result<()> {
    fs::create_dir_all(destination)?;
    ensure!(
        origin == DEFAULT_ORIGIN
            || destination.canonicalize().expect("created above")
                != root().canonicalize().expect("the checkout"),
        "build {origin} into a separate directory"
    );
    Ok(())
}

type Files = Vec<(String, Vec<u8>)>;

fn static_files(source: &Path) -> Result<Files> {
    let mut files = Files::new();
    for name in STATIC_FILES {
        let text = fs::read_to_string(source.join(name)).context(name)?;
        files.push((name.to_owned(), localize(&text, origin()).into()));
    }
    for entry in entries(&source.join("assets")).context("assets")? {
        let name = entry.file_name().into_string().expect("ASCII asset name");
        let bytes = fs::read(entry.path()).with_context(|| name.clone())?;
        files.push((format!("assets/{name}"), bytes));
    }
    Ok(files)
}

fn utc_today() -> Date {
    Timestamp::now().to_zoned_datetime(TimeZone::UTC).date()
}

fn build_date(input: Option<&str>) -> Result<String> {
    let date = match input {
        Some(value) if !value.is_empty() => value
            .parse::<Date>()
            .context("BUILD_DATE must be YYYY-MM-DD")?,
        _ => utc_today(),
    };
    Ok(date.to_string())
}

/// Prepare every file before writing the first one. `source` holds the hand-written
/// styles, images and other static files.
fn build(source: &Path, destination: &Path, date: Option<&str>) -> Result<()> {
    let date = build_date(date)?;
    let site = model::load_site(&date)?;
    let html = olga_build::home::render(&site)?;
    let client = call(root(), "client", "renderClient", json!([site]))?;
    let client: HashMap<String, String> =
        serde_json::from_value(client).expect("renderClient returns sources by file name");
    let pages = data("page-layouts")
        .and_then(Layouts::parse)
        .and_then(|layouts| pages::generate(&site, &layouts))?;
    // Svelte and Terser are independent Node processes.
    let (fragments, scripts) = thread::scope(|scope| {
        let scripts = scope.spawn(|| assets::scripts(&client));
        let fragments = render::render(&site, &pages);
        (fragments, scripts.join().expect("script build panicked"))
    });
    let (fragments, scripts) = (fragments?, scripts?);
    let mut html = homepage(html, &site, &fragments, &scripts);
    let clarity = re!(r#"(?s)<script\s+type="text/javascript">(.*?)</script>"#)
        .captures(&html)
        .expect("the template contains the Clarity script");
    let hash = digest(&clarity[1]);
    let script = |url: &str| format!("<script src=\"{url}\" defer></script>\n  ");
    let app = script(&scripts.app);
    let tools = script(&scripts.tools);
    let subpages: Vec<_> = pages
        .iter()
        .zip(&fragments.bodies)
        .map(|(page, body)| render::document(&site, page, body, &clarity[0], &app, &tools))
        .collect();
    let (home, detail) = build_css(source, &html, &subpages)?;
    let home_url = format!("/home.min.css?v={}", fingerprint(&home));
    let detail_link = format!(
        "<link rel=\"stylesheet\" href=\"/detail.min.css?v={}\">",
        fingerprint(&detail)
    );
    replace(
        &mut html,
        re!(r#"<link rel="stylesheet" href="/home\.min\.css(?:\?v=[^"]+)?"[^>]*>"#),
        &format!(
            "<link rel=\"stylesheet\" href=\"{home_url}\" integrity=\"sha256-{}\">",
            digest(&home)
        ),
    );
    let (brief, full) = corpus::corpus(&site)?;

    let mut files: Files = scripts
        .files
        .into_iter()
        .map(|(file, code)| (file, code.as_ref().to_vec()))
        .collect();
    let mut add = |file: &str, bytes: Vec<u8>| files.push((file.to_owned(), bytes));
    add("home.min.css", home);
    add("detail.min.css", detail);
    add("index.html", html.into());
    for (page, html) in pages.iter().zip(subpages) {
        let styled = html.replace("<!-- detail stylesheet -->", &detail_link);
        add(
            &format!("{}/index.html", page.path.dir()),
            render::strip_blank_indentation(&styled).into_owned().into(),
        );
    }
    let meta = &site["copy"]["meta"];
    add(
        "sitemap.xml",
        sitemap(&pages, &date, text(&meta["imageTitle"])).into(),
    );
    add(
        "humans.txt",
        localize(text(&meta["humans"]), origin()).into(),
    );
    let mut card: Value =
        serde_json::from_str(include_str!("../../templates/server-card.json")).unwrap();
    card["title"] = meta["serverTitle"].clone();
    card["description"] = meta["serverDescription"].clone();
    card["disclaimer"] = meta["serverDisclaimer"].clone();
    card["links"]["telegram_bot"] = site["authorProfile"]["telegramBotUrl"].clone();
    card["links"]["author_contact"] = site["catalog"]["contact"]["telegramUrl"].clone();
    add(
        ".well-known/mcp/server-card.json",
        localize(&format!("{card:#}\n"), origin()).into(),
    );
    for (name, code) in client {
        if destination == source || matches!(name.as_str(), "contact-config.js" | "registration.js")
        {
            add(&name, code.into());
        }
    }
    add("llms.txt", brief.into());
    add("llms-full.txt", full.into());
    let copied = (destination != source).then(|| static_files(source));
    files.extend(copied.transpose()?.unwrap_or_default());

    let mut output = output::Output::new(destination);
    for (file, bytes) in files {
        output.write(&file, bytes)?;
    }
    output.finish()?;
    println!(
        "Generated {} HTML URLs, sitemap.xml, llms.txt and llms-full.txt.",
        pages.len() + 1
    );
    println!("CSP script-src hash: 'sha256-{hash}'");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn build_generates_consistent_pages_assets_and_manifest_in_a_separate_tree() {
        let dir = tempfile::tempdir().unwrap();
        build(root(), dir.path(), Some("2028-02-29")).unwrap();
        let read = |file: &str| fs::read_to_string(dir.path().join(file)).unwrap();
        let home = read("index.html");
        assert!(home.contains("data-legacy-ids="));
        assert!(home.contains(&format!(
            "/app.min.js?v={}",
            fingerprint(read("app.min.js"))
        )));
        assert!(home.contains(&format!("sha256-{}", digest(read("home.min.css")))));
        let sitemap = read("sitemap.xml");
        assert_eq!(
            sitemap.matches("<loc>").count(),
            sitemap.matches("<lastmod>2028-02-29</lastmod>").count()
        );
        assert_eq!(sitemap.matches("<image:loc>").count(), 1);
        let manifest: Value = serde_json::from_str(&read("data/generated-pages.json")).unwrap();
        let pages = manifest["pages"].as_object().unwrap();
        assert!(!pages.is_empty());
        let css = format!("/detail.min.css?v={}", fingerprint(read("detail.min.css")));
        let brief = read("llms.txt");
        let full = read("llms-full.txt");
        for (file, checksum) in pages {
            let url = public_url(&format!("/{}", file.strip_suffix("index.html").unwrap()));
            let html = read(file);
            assert_eq!(checksum, &digest(&html), "{file}");
            assert!(sitemap.contains(&format!("<loc>{url}</loc>")));
            assert!(html.contains(&css));
            assert!(html.contains(&format!("rel=\"canonical\" href=\"{url}\"")));
            assert!(brief.contains(&url), "missing from llms.txt: {url}");
            assert!(full.contains(&url), "missing from llms-full.txt: {url}");
        }
    }

    #[test]
    fn unusable_sources_stop_the_build_before_the_first_write() {
        let source = tempfile::tempdir().unwrap();
        let source = source.path();
        let output = tempfile::tempdir().unwrap();
        let failure = || {
            let error = build(source, output.path(), Some("2028-02-29")).unwrap_err();
            assert_eq!(fs::read_dir(output.path()).unwrap().count(), 0);
            error.to_string()
        };
        assert_eq!(failure(), "app.js");
        fs::create_dir(source.join("scripts")).unwrap();
        for file in ["app.js", "tools.js", "scripts/lazy-media.js"] {
            fs::write(source.join(file), "").unwrap();
        }
        for file in ["style.css", "registration.css"] {
            fs::write(source.join(file), "").unwrap();
        }
        for file in ["favicon.svg", "robots.txt"] {
            assert_eq!(failure(), file);
            fs::write(source.join(file), "").unwrap();
        }
        assert_eq!(failure(), "assets");
        fs::create_dir_all(source.join("assets/folder")).unwrap();
        assert_eq!(failure(), "folder");

        // A build in place refreshes the client scripts and leaves the other sources alone.
        build(source, source, Some("2028-02-29")).unwrap();
        assert!(source.join("index.html").is_file());
        assert_ne!(fs::read_to_string(source.join("app.js")).unwrap(), "");
        assert_eq!(fs::read_to_string(source.join("robots.txt")).unwrap(), "");
    }

    #[test]
    fn homepage_reports_each_missing_insertion_point_without_requiring_redirects() {
        let html = r#"<strong>osancara.com</strong>
        <script src="/app.min.js"></script><script src="/tools.min.js"></script>
        <script type="application/ld+json">{}</script><a data-lead-telegram>Lead</a>
        <!-- guide-cta:start --><!-- guide-cta:end -->
        <!-- course-reviews:start --><!-- course-reviews:end -->"#;
        let fragments = render::Fragments {
            bodies: vec![],
            guide: String::new(),
            lead: String::new(),
            reviews: String::new(),
        };
        let scripts = assets::Scripts {
            files: vec![],
            app: "/app.js".into(),
            tools: "/tools.js".into(),
        };
        let render = |html: String| {
            std::panic::catch_unwind(|| homepage(html, &Value::Null, &fragments, &scripts))
        };
        assert!(render(html.to_owned()).unwrap().contains("/app.js"));
        for marker in [
            "osancara.com",
            "app.min.js",
            "tools.min.js",
            "application/ld+json",
            "data-lead-telegram",
            "guide-cta:start",
            "course-reviews:end",
        ] {
            let panic = render(html.replace(marker, "absent")).unwrap_err();
            let message = panic.downcast_ref::<String>().unwrap().replace('\\', "");
            assert!(
                message.contains("homepage placeholder missing"),
                "{message}"
            );
            assert!(message.contains(marker), "{message}");
        }
    }

    #[test]
    fn a_file_cannot_be_used_as_a_build_directory_or_its_parent() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("existing");
        fs::write(&file, "keep").unwrap();
        for path in [file.clone(), file.join("site")] {
            let error = check_destination(&path, DEFAULT_ORIGIN).unwrap_err();
            assert!(error.is::<std::io::Error>(), "{error}");
        }
        assert_eq!(fs::read_to_string(file).unwrap(), "keep");
    }

    #[test]
    fn missing_or_empty_build_date_defaults_to_utc_today() {
        for input in [None, Some("")] {
            let before = utc_today().to_string();
            let date = build_date(input).unwrap();
            let after = utc_today().to_string();
            assert!((before..=after).contains(&date));
        }
    }
}
