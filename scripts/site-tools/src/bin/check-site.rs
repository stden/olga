use anyhow::{Context, Result, ensure};
use html_escape::decode_html_entities;
use percent_encoding::percent_decode_str;
use regex::Regex;
use serde_json::Value;
use site_tools::{build_css, digest, entries, fingerprint, re, root};
use std::collections::{BTreeMap, HashSet};
use std::{fs, path::Path};
use unicode_segmentation::UnicodeSegmentation;
use url::Url;

const ORIGIN: &str = "http://osancara.com";
const MCP_URL: &str = "https://olga.hara.center/mcp";
const SECTIONS: &[&str] = &[
    "start",
    "courses",
    "articles",
    "lessons",
    "initiations",
    "practices",
    "test-sistemy-tela",
    "about",
    "faq",
    "contact",
];

#[derive(Default)]
struct Violations(Vec<String>);

impl Violations {
    fn check(&mut self, valid: bool, error: impl Into<String>) {
        if !valid {
            self.0.push(error.into());
        }
    }

    fn finish(self) -> Result<()> {
        ensure!(
            self.0.is_empty(),
            "Site audit failed:\n  - {}",
            self.0.join("\n  - ")
        );
        Ok(())
    }
}

struct Page {
    body: String,
    ids: HashSet<String>,
}

fn capture<'a>(pattern: &Regex, text: &'a str) -> &'a str {
    pattern
        .captures(text)
        .map_or("", |m| m.get(1).unwrap().as_str())
}

fn script_hash(html: &str) -> Option<String> {
    re!(r#"(?s)<script\s+type="text/javascript">(.*?)</script>"#)
        .captures(html)
        .map(|cap| digest(&cap[1]))
}

fn inspect_page(label: &str, html: &str, errors: &mut Violations) -> Page {
    let count = re!(r"(?i)<h1\b[^>]*>").find_iter(html).count();
    errors.check(
        count == 1,
        format!("{label} must have exactly 1 <h1> (found {count})"),
    );
    errors.check(
        !re!(r"(?i)<style\b").is_match(html),
        format!("{label} contains an unexpected inline stylesheet"),
    );
    let mut ids = HashSet::new();
    for cap in re!(r#"\bid="([^"]+)""#).captures_iter(html) {
        errors.check(
            ids.insert(cap[1].to_owned()),
            format!("{label} has duplicate id=\"{}\"", &cap[1]),
        );
    }
    for (name, pattern) in [
        (
            "canonical",
            re!(r#"(?i)<link\s+rel="canonical"\s+href="http://osancara\.com/[^"]*""#),
        ),
        (
            "og:title",
            re!(r#"(?i)<meta\s+property="og:title"\s+content="[^"]+""#),
        ),
        (
            "og:description",
            re!(r#"(?i)<meta\s+property="og:description"\s+content="[^"]+""#),
        ),
        (
            "og:image",
            re!(r#"(?i)<meta\s+property="og:image"\s+content="http://osancara\.com/[^"]+""#),
        ),
        (
            "twitter:card",
            re!(r#"(?i)<meta\s+name="twitter:card"\s+content="[^"]+""#),
        ),
    ] {
        errors.check(pattern.is_match(html), format!("{label} missing {name}"));
    }
    if let Some(cap) =
        re!(r#"(?is)<script\s+type="application/ld\+json">(.*?)</script>"#).captures(html)
    {
        match serde_json::from_str::<Value>(&cap[1]) {
            Ok(data) => errors.check(
                data["@context"] == "https://schema.org",
                format!("{label} JSON-LD must have @context https://schema.org"),
            ),
            Err(error) => errors.0.push(format!("{label} invalid JSON-LD: {error}")),
        }
    } else {
        errors.0.push(format!(
            "{label} missing <script type=\"application/ld+json\">"
        ));
    }
    let body = re!(r"(?is)<style\b[^>]*>.*?</style>|<script\b[^>]*>.*?</script>")
        .replace_all(html, "")
        .into_owned();
    Page { body, ids }
}

fn inspect_home(html: &str, body: &str, errors: &mut Violations) {
    errors.check(
        re!(r#"(?i)<html[^>]*\blang="ru""#).is_match(html),
        "index.html must declare <html lang=\"ru\">",
    );
    let title = capture(re!(r"(?is)<title>(.*?)</title>"), html);
    errors.check(
        !title.trim().is_empty(),
        "index.html must have a non-empty <title>",
    );
    let desc = capture(
        re!(r#"(?i)<meta\s+name="description"\s+content="([^"]*)""#),
        html,
    );
    errors.check(
        !desc.trim().is_empty(),
        "index.html must have a non-empty <meta name=\"description\">",
    );
    errors.check(
        !re!(r"(?i)\sstyle\s*=").is_match(body),
        "index.html contains forbidden inline style= attribute",
    );
    errors.check(
        !re!(r"(?i)\son[a-z]+\s*=").is_match(body),
        "index.html contains forbidden inline event handler attribute (on*=)",
    );
    let daily = capture(
        re!(r#"(?is)<section\b[^>]*\bid="daily"[^>]*>(.*?)<!-- guide-cta:end -->"#),
        body,
    );
    errors.check(
        daily.contains(r#"id="guide""#) && re!(r#"<a\b[^>]*href="https://t\.me/"#).is_match(daily),
        "The #daily section must contain a Telegram link to request the PDF guide",
    );
}

fn inspect_detail(label: &str, html: &str, ids: &HashSet<String>, errors: &mut Violations) {
    let contents = capture(
        re!(r#"(?is)<nav\b[^>]*aria-label="Содержание страницы"[^>]*>(.*?)</nav>"#),
        html,
    );
    for id in ["overview", "theory", "benefits", "related", "access"] {
        errors.check(
            ids.contains(id) && contents.contains(&format!("href=\"#{id}\"")),
            format!("{label} must link to #{id} from the table of contents"),
        );
    }
    let theory = capture(
        re!(r#"(?is)<section\b[^>]*\sid="theory"[^>]*>(.*?)</section>"#),
        html,
    );
    let words: usize = re!(r"(?is)<p>(.*?)</p>")
        .captures_iter(theory)
        .map(|p| {
            let text = re!(r"<[^>]+>").replace_all(&p[1], " ");
            decode_html_entities(&text).unicode_words().count()
        })
        .sum();
    errors.check(
        (300..=500).contains(&words),
        format!("{label} theory has {words} words, expected 300–500"),
    );
    let benefits = capture(
        re!(r#"(?is)<section\b[^>]*\sid="benefits"[^>]*>(.*?)</section>"#),
        html,
    );
    let count = re!(r"(?i)<li>").find_iter(benefits).count();
    errors.check(
        (3..=4).contains(&count),
        format!("{label} has {count} benefits, expected 3–4"),
    );
}

fn inspect_images(
    root: &Path,
    html: &str,
    body: &str,
    refs: &mut HashSet<String>,
    errors: &mut Violations,
) -> Result<()> {
    for cap in re!(r"(?i)<img\b([^>]*)>").captures_iter(body) {
        let attrs = &cap[1];
        let snippet: String = attrs.chars().take(80).collect();
        errors.check(
            re!(r"(?i)\bwidth\s*=").is_match(attrs) && re!(r"(?i)\bheight\s*=").is_match(attrs),
            format!("<img> missing width or height attribute: <img{snippet}>"),
        );
        errors.check(
            re!(r"(?i)\balt\s*=").is_match(attrs),
            format!("<img> missing alt attribute: <img{snippet}>"),
        );
    }
    for (document, tags, attribute, label) in [
        (
            body,
            re!(r"(?i)<img\b[^>]*>"),
            re!(r#"(?i)\bsrc="([^"]+)""#),
            "<img> src",
        ),
        (
            body,
            re!(r"(?i)<img\b[^>]*>"),
            re!(r#"(?i)\bsrcset="([^"]+)""#),
            "<img> srcset",
        ),
        (
            body,
            re!(r"(?i)<source\b[^>]*>"),
            re!(r#"(?i)\bsrcset="([^"]+)""#),
            "<source> srcset",
        ),
        (
            html,
            re!(r#"(?i)<link\b[^>]*rel="preload"[^>]*>"#),
            re!(r#"(?i)\bimagesrcset="([^"]+)""#),
            "<link preload> imagesrcset",
        ),
    ] {
        for tag in tags.find_iter(document) {
            for part in capture(attribute, tag.as_str()).split(',') {
                let Some(url) = part.split_whitespace().next() else {
                    continue;
                };
                let (path, query) = url.split_once('?').unwrap_or((url, ""));
                let Some(name) = path.strip_prefix("/assets/") else {
                    continue;
                };
                refs.insert(name.to_owned());
                let file = root.join("assets").join(name);
                if !file.exists() {
                    errors
                        .0
                        .push(format!("Missing image asset referenced by {label}: {path}"));
                } else if query.starts_with("v=") {
                    let expected = fingerprint(fs::read(file)?);
                    errors.check(
                        query == format!("v={expected}"),
                        format!("Stale image version in {label}: {url}"),
                    );
                }
            }
        }
    }
    Ok(())
}

fn inspect_assets(root: &Path, mut refs: HashSet<String>, errors: &mut Violations) -> Result<()> {
    let mut pending: Vec<String> = ["app.min.js", "tools.min.js"]
        .into_iter()
        .map(|loader| fs::read_to_string(root.join(loader)).with_context(|| loader.to_owned()))
        .collect::<Result<_>>()?;
    while let Some(code) = pending.pop() {
        for m in re!(r"/assets/([a-z-]+-([a-f0-9]{12})\.(?:js|css))").captures_iter(&code) {
            let file = &m[1];
            if !refs.insert(file.to_owned()) {
                continue;
            }
            let bytes =
                fs::read(root.join("assets").join(file)).with_context(|| file.to_owned())?;
            errors.check(
                fingerprint(&bytes) == m[2],
                format!("Invalid fingerprint for {file}"),
            );
            if file.ends_with(".js") {
                pending.push(String::from_utf8_lossy(&bytes).into_owned());
            }
        }
    }
    for entry in entries(&root.join("assets"))? {
        let name = entry.file_name().to_string_lossy().into_owned();
        errors.check(
            refs.contains(&name),
            format!("Unreferenced asset file in assets/: {name}"),
        );
    }
    Ok(())
}

fn inspect_home_style(root: &Path, html: &str, errors: &mut Violations) -> Result<()> {
    let path = root.join("home.min.css");
    if !path.exists() {
        errors
            .0
            .push("Missing home.min.css (run npm run build)".to_owned());
        return Ok(());
    }
    let css = fs::read(path)?;
    let link = format!(
        r#"<link rel="stylesheet" href="/home.min.css?v={}" integrity="sha256-{}">"#,
        fingerprint(&css),
        digest(&css)
    );
    let styles = re!(r#"(?i)<link\b[^>]*\brel="stylesheet"[^>]*>"#)
        .find_iter(html)
        .map(|m| m.as_str());
    errors.check(
        styles.eq([link.as_str()]),
        "index.html must load the current home.min.css with its SHA-256 integrity hash",
    );
    errors.check(
        css == build_css(root, html, &[])?.0,
        "home.min.css does not match style.css and registration.css (run npm run build)",
    );
    Ok(())
}

fn check_caddy(path: &str, raw: &str, hash: &str, errors: &mut Violations) {
    let block = if path.ends_with(".toml") {
        re!(r#"domain\s*=\s*"olga\.hara\.center""#)
            .find(raw)
            .map(|m| raw[m.start()..].split("\n[[routes]]").next().unwrap())
    } else {
        re!(r"(?s)\bolga\.hara\.center\s*\{.*?\n\}")
            .find(raw)
            .map(|m| m.as_str())
    };
    let Some(block) = block else {
        errors
            .0
            .push(format!("Could not locate olga.hara.center block in {path}"));
        return;
    };
    errors.check(
        re!(r"root\s+\*\s+/srv/olga\b").is_match(block),
        format!("{path}: olga.hara.center block does not set \"root * /srv/olga\""),
    );
    let csp = capture(re!(r#"Content-Security-Policy\s+"([^"]+)""#), block);
    if csp.is_empty() {
        errors.0.push(format!(
            "{path}: missing Content-Security-Policy in olga.hara.center block"
        ));
        return;
    }
    errors.check(
        !csp.contains("'unsafe-inline'"),
        format!("{path}: CSP must not use 'unsafe-inline'"),
    );
    errors.check(
        re!(r"(?:^|;)\s*style-src\s+[^;]*'self'").is_match(csp),
        format!("{path}: CSP style-src must allow same-origin stylesheets"),
    );
    let scripts = capture(re!(r"(?:^|;)\s*script-src\s+([^;]+)"), csp);
    let expected = format!("'sha256-{hash}'");
    errors.check(
        scripts.contains(&expected),
        format!("{path}: CSP missing script hash {expected}"),
    );
}

fn inspect_sitemap(root: &Path, errors: &mut Violations) -> Result<HashSet<String>> {
    let sitemap = fs::read_to_string(root.join("sitemap.xml"))?;
    errors.check(
        sitemap.contains("<urlset") && sitemap.contains("http://osancara.com/"),
        "sitemap.xml must contain <urlset> and http://osancara.com/",
    );
    let mut paths = HashSet::new();
    for cap in re!(r"<loc>http://osancara\.com([^<]*)</loc>").captures_iter(&sitemap) {
        let path = &cap[1];
        errors.check(
            paths.insert(path.to_owned()),
            "sitemap.xml contains duplicate URLs",
        );
        let file = root.join(path.trim_start_matches('/')).join("index.html");
        errors.check(
            file.exists(),
            format!(
                "sitemap.xml URL {ORIGIN}{path} missing target file {}",
                file.display()
            ),
        );
    }
    let robots = fs::read_to_string(root.join("robots.txt"))?;
    errors.check(
        robots.contains("Sitemap: http://osancara.com/sitemap.xml")
            && robots.contains("Disallow: /mcp"),
        "robots.txt must contain Sitemap: http://osancara.com/sitemap.xml and Disallow: /mcp",
    );
    let llms = root.join("llms.txt");
    if llms.exists() {
        let content = fs::read_to_string(llms)?;
        for path in [
            "/sitemap.xml",
            "/courses/",
            "/articles/",
            "/lessons/",
            "/initiations/",
            "/practices/",
        ] {
            errors.check(
                content.contains(&format!("{ORIGIN}{path}")),
                format!("llms.txt must reference {ORIGIN}{path}"),
            );
        }
        errors.check(
            content.contains(MCP_URL),
            format!("llms.txt must reference {MCP_URL}"),
        );
    } else {
        errors.0.push("llms.txt is missing".to_owned());
    }
    Ok(paths)
}

fn subpages(root: &Path, errors: &mut Violations) -> Vec<String> {
    let mut paths = Vec::new();
    for section in SECTIONS {
        let dir = root.join(section);
        let Ok(items) = entries(&dir) else {
            errors
                .0
                .push(format!("Missing section directory {section}/"));
            continue;
        };
        if dir.join("index.html").exists() {
            paths.push(format!("/{section}/"));
        }
        for entry in items {
            if entry.path().is_dir() {
                paths.push(format!(
                    "/{section}/{}/",
                    entry.file_name().to_string_lossy()
                ));
            }
        }
    }
    paths.sort();
    paths
}

fn inspect_links(
    pages: &BTreeMap<String, Page>,
    sitemap: &HashSet<String>,
    errors: &mut Violations,
) -> Result<usize> {
    let mut count = 0;
    for (path, page) in pages {
        errors.check(
            sitemap.contains(path),
            format!("{path} is missing from sitemap.xml"),
        );
        errors.check(
            !page
                .body
                .contains(r#"href="/guides/5-ezhednevnyh-praktik.pdf""#),
            format!("{path} links to the old public PDF download"),
        );
        let base = Url::parse(&format!("{ORIGIN}{path}")).expect("absolute site path");
        for cap in re!(r#"(?i)<(?:a|form)\b[^>]*\s(?:href|action)="([^"]*#[^"]+)""#)
            .captures_iter(&page.body)
        {
            let href = &cap[1];
            let url = base.join(&decode_html_entities(href))?;
            let Some(fragment) = url.fragment() else {
                continue;
            };
            if url.origin() != base.origin() || fragment.is_empty() {
                continue;
            }
            count += 1;
            let target = url.path().strip_suffix("/index.html").unwrap_or(url.path());
            let target = format!("{}/", target.trim_end_matches('/'));
            let id = percent_decode_str(fragment).decode_utf8()?;
            errors.check(
                pages
                    .get(&target)
                    .is_some_and(|p| p.ids.contains(id.as_ref())),
                format!("Broken internal anchor {href} on {path}"),
            );
        }
    }
    Ok(count)
}

// Unit tests supply their own Caddy files instead of inspecting the host.
#[cfg(not(test))]
const CADDY_PATHS: &[&str] = &[
    "/etc/caddy/Caddyfile",
    "/srv/HELS/Caddyfile",
    "/srv/HELS/config/caddy/routes.toml",
];
#[cfg(test)]
const CADDY_PATHS: &[&str] = &[];

fn main() -> Result<()> {
    audit(root(), CADDY_PATHS)
}

fn inspect_caddy(paths: &[&str], hash: &str, errors: &mut Violations) -> Result<()> {
    for path in paths {
        if Path::new(path).exists() {
            check_caddy(path, &fs::read_to_string(path)?, hash, errors);
        }
    }
    Ok(())
}

fn audit(root: &Path, caddy: &[&str]) -> Result<()> {
    let mut errors = Violations::default();
    let html = fs::read_to_string(root.join("index.html"))?;
    let home = inspect_page("index.html", &html, &mut errors);
    inspect_home(&html, &home.body, &mut errors);
    let mut assets = HashSet::new();
    inspect_images(root, &html, &home.body, &mut assets, &mut errors)?;
    inspect_home_style(root, &html, &mut errors)?;
    let hash = script_hash(&html);
    if let Some(hash) = &hash {
        inspect_caddy(caddy, hash, &mut errors)?;
    } else {
        errors.0.push(
            "index.html missing Clarity <script type=\"text/javascript\">...</script>".to_owned(),
        );
    }

    let sitemap = inspect_sitemap(root, &mut errors)?;
    let mut pages = BTreeMap::from([("/".to_owned(), home)]);
    let style_hash = fingerprint(fs::read(root.join("detail.min.css"))?);
    let style_link = format!(r#"<link rel="stylesheet" href="/detail.min.css?v={style_hash}">"#);
    for path in subpages(root, &mut errors) {
        let label = format!("{}index.html", path.trim_start_matches('/'));
        let file = root.join(&label);
        if !file.exists() {
            errors.0.push(format!("Missing generated subpage {label}"));
            continue;
        }
        let html = fs::read_to_string(file)?;
        let page = inspect_page(&label, &html, &mut errors);
        errors.check(
            html.contains(&style_link),
            format!("{label} does not load the current detail stylesheet"),
        );
        errors.check(
            hash.is_some() && script_hash(&html) == hash,
            format!("{label} Clarity <script> CSP hash does not match index.html"),
        );
        if re!(r"^/(?:lessons|initiations)/[^/]+/$").is_match(&path) {
            inspect_detail(&label, &html, &page.ids, &mut errors);
        }
        inspect_images(root, &html, &page.body, &mut assets, &mut errors)?;
        pages.insert(path, page);
    }
    inspect_assets(root, assets, &mut errors)?;
    let anchors = inspect_links(&pages, &sitemap, &mut errors)?;
    errors.finish()?;
    println!(
        "Site audit passed ({anchors} internal anchor links, {} subpages, {} sitemap URLs, CSP hashes and assets verified).",
        pages.len() - 1,
        sitemap.len()
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn checks_relative_and_encoded_fragments_but_skips_external_links() {
        let home = Page {
            body: r##"<a href="faq/&#65;"><a href="faq/index.html#%D0%B4%D0%B0"><form action="/faq#no"><a href="https://other.example/#x">"##.to_owned(),
            ids: HashSet::new(),
        };
        let faq = Page {
            body: String::new(),
            ids: HashSet::from(["да".to_owned()]),
        };
        let pages = BTreeMap::from([("/".to_owned(), home), ("/faq/".to_owned(), faq)]);
        let mut errors = Violations::default();
        assert_eq!(
            inspect_links(&pages, &pages.keys().cloned().collect(), &mut errors).unwrap(),
            2
        );
        assert_eq!(errors.0, ["Broken internal anchor /faq#no on /"]);
        let mut pages = pages;
        pages.get_mut("/").unwrap().body = r##"<a href="#%FF">"##.to_owned();
        assert!(inspect_links(&pages, &HashSet::new(), &mut errors).is_err());
    }

    #[test]
    fn checks_policy_only_in_matching_caddy_route() {
        let input = r#"domain = "olga.hara.center"
root * /srv/olga
Content-Security-Policy "style-src 'self'; script-src 'self' 'sha256-found'"
[[routes]]
Content-Security-Policy "style-src 'self'; script-src 'sha256-other'""#;
        let mut errors = Violations::default();
        check_caddy("routes.toml", input, "found", &mut errors);
        assert!(errors.0.is_empty());
        check_caddy("routes.toml", input, "other", &mut errors);
        assert_eq!(
            errors.0,
            ["routes.toml: CSP missing script hash 'sha256-other'"]
        );
    }

    #[test]
    fn rejects_invalid_metadata_duplicate_ids_and_inline_styles() {
        let html = r#"<h1 id="x">Title</h1><p id="x"></p><style>body{}</style><script type="application/ld+json">?</script>"#;
        let mut errors = Violations::default();
        let page = inspect_page("test", html, &mut errors);
        assert!(!page.body.contains("<style>"));
        assert!(!page.body.contains("<script"));
        let message = errors.finish().unwrap_err().to_string();
        for issue in [
            "duplicate id",
            "missing canonical",
            "invalid JSON-LD",
            "inline stylesheet",
        ] {
            assert!(message.contains(issue));
        }
    }

    #[test]
    fn deployed_pages_are_consistent_with_the_sitemap_css_and_assets() -> Result<()> {
        main()
    }

    #[test]
    fn article_hub_and_nested_pages_are_audited() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        fs::create_dir_all(root.join("articles/topic")).unwrap();
        fs::write(root.join("articles/index.html"), "").unwrap();
        fs::write(root.join("articles/topic/index.html"), "").unwrap();
        let mut errors = Violations::default();
        assert_eq!(
            subpages(root, &mut errors),
            ["/articles/", "/articles/topic/"]
        );
    }

    #[test]
    fn audit_propagates_unreadable_inputs_before_reporting_page_violations() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        fs::create_dir(root.join("assets")).unwrap();
        fs::create_dir(root.join("lessons")).unwrap();
        let files = [
            "index.html",
            "app.min.js",
            "tools.min.js",
            "sitemap.xml",
            "robots.txt",
            "llms.txt",
            "lessons/index.html",
        ];
        for file in files {
            fs::write(root.join(file), "").unwrap();
        }
        fs::write(root.join("detail.min.css"), "body{}").unwrap();

        for file in files {
            let path = root.join(file);
            fs::write(&path, [0xff]).unwrap();
            let err = audit(root, &[]).unwrap_err();
            assert_eq!(
                err.downcast_ref::<std::io::Error>().unwrap().kind(),
                std::io::ErrorKind::InvalidData,
                "{file}"
            );
            fs::write(path, "").unwrap();
        }
        fs::write(
            root.join("index.html"),
            r#"<body><a href="https://invalid:port/#id">link</a></body>"#,
        )
        .unwrap();
        let err = audit(root, &[]).unwrap_err();
        assert_eq!(
            err.downcast_ref::<url::ParseError>(),
            Some(&url::ParseError::InvalidPort)
        );
        fs::write(root.join("index.html"), "").unwrap();
        fs::remove_dir(root.join("assets")).unwrap();
        let err = audit(root, &[]).unwrap_err();
        assert_eq!(
            err.downcast_ref::<std::io::Error>().unwrap().kind(),
            std::io::ErrorKind::NotFound
        );
    }

    #[test]
    fn directories_cannot_stand_in_for_versioned_files() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        for (path, html) in [
            (
                "assets/cover.avif",
                r#"<img src="/assets/cover.avif?v=old">"#,
            ),
            ("home.min.css", ""),
        ] {
            fs::create_dir_all(root.join(path)).unwrap();
            fs::write(root.join("index.html"), html).unwrap();
            let err = audit(root, &[]).unwrap_err();
            assert_eq!(
                err.downcast_ref::<std::io::Error>().unwrap().kind(),
                std::io::ErrorKind::IsADirectory,
                "{path}"
            );
        }
    }

    /// Every file or directory that the audit opens can be unreadable on its own.
    #[test]
    fn audit_reports_each_unreadable_path() {
        const CLARITY: &str = r#"<script type="text/javascript">run()</script>"#;
        const IMAGE: &str = r#"<img src="/assets/a.webp?v=1">"#;
        for (home, lesson, broken) in [
            ("", "", "home.min.css"),
            ("", "", "detail.min.css"),
            ("", "", "assets"),
            (CLARITY, "", "Caddyfile"),
            (IMAGE, "", "assets/a.webp"),
            ("", IMAGE, "assets/a.webp"),
        ] {
            let dir = tempfile::tempdir().unwrap();
            let root = dir.path();
            fs::create_dir(root.join("lessons")).unwrap();
            for (file, content) in [
                ("index.html", home),
                ("lessons/index.html", lesson),
                ("app.min.js", ""),
                ("tools.min.js", ""),
                ("detail.min.css", ""),
                ("sitemap.xml", ""),
                ("robots.txt", ""),
            ] {
                fs::write(root.join(file), content).unwrap();
            }
            // A directory cannot be read as a file, nor a file listed as a directory.
            let path = root.join(broken);
            if broken == "assets" {
                fs::write(path, "").unwrap();
            } else {
                let _ = fs::remove_file(&path);
                fs::create_dir_all(path).unwrap();
                fs::create_dir_all(root.join("assets")).unwrap();
            }
            let caddy = root.join("Caddyfile");
            let error = audit(root, &[caddy.to_str().unwrap()]).unwrap_err();
            assert!(error.is::<std::io::Error>(), "{broken}: {error}");
        }
    }

    #[test]
    fn audit_stops_when_the_home_stylesheet_cannot_be_rebuilt() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        fs::create_dir(root.join("assets")).unwrap();
        fs::create_dir(root.join("scripts")).unwrap();
        for file in ["index.html", "home.min.css"] {
            fs::write(root.join(file), "").unwrap();
        }
        for file in ["app.js", "tools.js", "scripts/lazy-media.js", "style.css"] {
            fs::write(root.join(file), [0xff]).unwrap();
            let err = audit(root, &[]).unwrap_err();
            assert_eq!(
                err.downcast_ref::<std::io::Error>().unwrap().kind(),
                std::io::ErrorKind::InvalidData,
                "{file}"
            );
            fs::write(root.join(file), "").unwrap();
        }
        let missing = audit(root, &[]).unwrap_err();
        assert_eq!(
            missing.downcast_ref::<std::io::Error>().unwrap().kind(),
            std::io::ErrorKind::NotFound
        );
        fs::write(root.join("registration.css"), ". {color:red}").unwrap();
        let error = audit(root, &[]).unwrap_err();
        assert!(error.to_string().contains("style.css"), "{error}");
    }

    #[test]
    fn reports_missing_pages_styles_scripts_and_crawler_metadata_together() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        fs::create_dir(root.join("assets")).unwrap();
        fs::create_dir_all(root.join("lessons/no-page")).unwrap();
        fs::create_dir(root.join("articles")).unwrap();
        fs::write(root.join("assets/steps.avif"), "image").unwrap();
        fs::write(
            root.join("articles/index.html"),
            r#"<img src="/assets/steps.avif"><img src="/assets/missing-example.avif">"#,
        )
        .unwrap();
        for file in ["app.min.js", "tools.min.js", "detail.min.css", "robots.txt"] {
            fs::write(root.join(file), "").unwrap();
        }
        fs::write(
            root.join("index.html"),
            r#"<img src="/assets/missing.webp"><img src="https://example.test/a.webp" alt="" width="1" height="1">"#,
        ).unwrap();
        fs::write(
            root.join("sitemap.xml"),
            format!("<urlset><loc>{ORIGIN}/</loc><loc>{ORIGIN}/</loc></urlset>"),
        )
        .unwrap();
        let error = audit(root, &[]).unwrap_err().to_string();
        for issue in [
            "missing <script type=\"application/ld+json\">",
            "Missing generated subpage lessons/no-page/index.html",
            "Missing section directory",
            "missing Clarity",
            "Missing home.min.css",
            "Missing image asset referenced by <img> src: /assets/missing.webp",
            "Missing image asset referenced by <img> src: /assets/missing-example.avif",
            "duplicate URLs",
            "llms.txt is missing",
        ] {
            assert!(error.contains(issue), "{issue} absent from {error}");
        }
        assert!(!error.contains("https://example.test/a.webp"));
        assert!(!error.contains("Unreferenced asset file in assets/: steps.avif"));
    }

    #[test]
    fn stale_references_and_missing_chunks_identify_the_asset() -> Result<()> {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        fs::create_dir(root.join("assets")).unwrap();
        fs::write(root.join("assets/a.webp"), "image").unwrap();
        fs::write(root.join("app.min.js"), "").unwrap();
        fs::write(root.join("tools.min.js"), "").unwrap();
        let mut errors = Violations::default();
        inspect_images(
            root,
            "",
            r#"<img src="/assets/a.webp?v=old" alt="" width="1" height="1">"#,
            &mut HashSet::new(),
            &mut errors,
        )
        .unwrap();
        assert_eq!(
            errors.0,
            ["Stale image version in <img> src: /assets/a.webp?v=old"]
        );
        fs::write(root.join("app.min.js"), "/assets/lazy-123456abcdef.js").unwrap();
        let err = inspect_assets(root, HashSet::new(), &mut errors).unwrap_err();
        assert_eq!(err.to_string(), "lazy-123456abcdef.js");

        let css_bytes = b".holiday{opacity:1}";
        let css_hash = fingerprint(css_bytes);
        let css_name = format!("holiday-{css_hash}.css");
        fs::write(root.join("assets").join(&css_name), css_bytes).unwrap();
        let js_body = format!("/assets/{css_name}");
        let js_hash = fingerprint(js_body.as_bytes());
        let js_name = format!("holiday-{js_hash}.js");
        fs::write(root.join("assets").join(&js_name), js_body).unwrap();
        fs::write(
            root.join("app.min.js"),
            format!("/assets/{js_name} /assets/{js_name}"),
        )
        .unwrap();
        fs::write(root.join("assets/a.webp"), "image").unwrap();
        let mut transitive_errors = Violations::default();
        inspect_assets(
            root,
            HashSet::from(["a.webp".into()]),
            &mut transitive_errors,
        )
        .unwrap();
        assert!(transitive_errors.0.is_empty(), "{:?}", transitive_errors.0);
        Ok(())
    }

    #[test]
    fn caddy_requires_matching_domain_and_policy() {
        let dir = tempfile::tempdir().unwrap();
        let config = dir.path().join("Caddyfile");
        let path = config.to_str().unwrap();
        let mut errors = Violations::default();
        inspect_caddy(&[path], "hash", &mut errors).unwrap();
        assert!(errors.0.is_empty());
        fs::write(&config, "other.test {\n}").unwrap();
        inspect_caddy(&[path], "hash", &mut errors).unwrap();
        assert!(errors.0[0].contains("Could not locate"));
        fs::write(&config, "olga.hara.center {\nroot * /srv/olga\n}").unwrap();
        inspect_caddy(&[path], "hash", &mut errors).unwrap();
        assert!(errors.0[1].contains("missing Content-Security-Policy"));
    }
}
