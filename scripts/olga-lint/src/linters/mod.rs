pub mod a11y;
pub mod content;
pub mod eeat;
pub mod geo;
pub mod media;
pub mod schema;
pub mod seo;
pub mod ymyl;

use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};

use crate::html::parse_html;
use crate::json::parse_json;
use crate::model::{Category, LintContext, PageInfo, PageKind};

const SKIP_DIRS: &[&str] = &[
    "node_modules",
    ".git",
    ".lighthouseci",
    "docs",
    "mcp-server",
    "scripts",
    "tests",
    ".github",
];

fn site_entry(
    root: &Path,
    entry: std::io::Result<fs::DirEntry>,
) -> Result<(PathBuf, String), String> {
    let path = entry
        .map_err(|e| format!("Failed reading dir entry: {e}"))?
        .path();
    let relative = path
        .strip_prefix(root)
        .map_err(|e| format!("strip_prefix error: {e}"))?
        .to_string_lossy()
        .replace('\\', "/");
    Ok((path, relative))
}

fn collect_files(
    root: &Path,
    start_dir: &Path,
    html_out: &mut Vec<String>,
    disk_out: &mut HashSet<String>,
) -> Result<(), String> {
    let mut stack = vec![start_dir.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let entries =
            fs::read_dir(&dir).map_err(|e| format!("Failed reading {}: {e}", dir.display()))?;
        for entry in entries {
            let (path, rel) = site_entry(root, entry)?;
            if path.is_dir() {
                let name = path.file_name().unwrap_or_default().to_string_lossy();
                if SKIP_DIRS.contains(&name.as_ref()) || name.starts_with('.') {
                    continue;
                }
                stack.push(path);
            } else if path.is_file() {
                disk_out.insert(rel.clone());
                if rel == "index.html" || rel.ends_with("/index.html") {
                    html_out.push(rel);
                }
            }
        }
    }
    Ok(())
}

fn make_page(rel_path: impl Into<String>, html: impl Into<String>) -> PageInfo {
    let rel_path = rel_path.into();
    let html = html.into();
    let kind = PageKind::from_rel_path(&rel_path);
    let doc = parse_html(&html);
    let parsed_json_ld = doc
        .json_ld_blocks
        .iter()
        .map(|raw| parse_json(raw))
        .collect();
    PageInfo {
        canonical_expected: kind.expected_canonical_url(&rel_path),
        rel_path,
        kind,
        html,
        doc,
        parsed_json_ld,
    }
}

pub fn run_all(root_dir: &Path, enabled: HashSet<Category>) -> Result<LintContext, String> {
    let mut html_paths = Vec::new();
    let mut disk_files = HashSet::new();
    collect_files(root_dir, root_dir, &mut html_paths, &mut disk_files)?;
    html_paths.sort();

    let mut pages = Vec::with_capacity(html_paths.len());
    for rel_path in html_paths {
        let full_path: PathBuf = root_dir.join(&rel_path);
        let html = fs::read_to_string(&full_path)
            .map_err(|e| format!("Failed reading {}: {e}", full_path.display()))?;
        pages.push(make_page(rel_path, html));
    }

    let mut ctx = LintContext {
        root_dir: root_dir.to_path_buf(),
        pages,
        enabled,
        findings: Vec::new(),
        stats: BTreeMap::new(),
        disk_files,
    };

    ymyl::check(&mut ctx);
    seo::check(&mut ctx);
    schema::check(&mut ctx);
    geo::check(&mut ctx);
    eeat::check(&mut ctx);
    content::check(&mut ctx);
    media::check(&mut ctx);
    a11y::check(&mut ctx);

    Ok(ctx)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{MCP_URL, PUBLIC_URL, Severity};
    use crate::test_support::TempSite;

    fn write_file(root: &Path, rel: &str, content: &str) {
        let full = root.join(rel);
        fs::create_dir_all(full.parent().unwrap()).expect("create parent");
        fs::write(full, content).expect("write fixture file");
    }

    #[test]
    fn catches_ymyl_claims_broken_schema_bad_anchor_and_media_errors() {
        let root = TempSite::new("errors");
        write_file(
            &root,
            "robots.txt",
            "User-agent: *\nAllow: /\nDisallow: /mcp\nSitemap: http://osancara.com/sitemap.xml\n",
        );
        write_file(
            &root,
            "llms.txt",
            "http://osancara.com/sitemap.xml https://olga.hara.center/mcp http://osancara.com/courses/ http://osancara.com/articles/ http://osancara.com/lessons/ http://osancara.com/initiations/ http://osancara.com/practices/",
        );
        write_file(
            &root,
            "sitemap.xml",
            "<urlset><url><loc>http://osancara.com/</loc></url></urlset>",
        );
        write_file(
            &root,
            "index.html",
            r##"<!DOCTYPE html>
<html lang="ru">
<head>
  <title>Тестовый заголовок достаточной длины для проверки</title>
  <meta name="description" content="Достаточно длинное тестовое описание для проверки правил SEO на главной странице сайта.">
  <link rel="canonical" href="http://osancara.com/">
  <meta property="og:title" content="t"><meta property="og:description" content="d"><meta property="og:url" content="http://osancara.com/"><meta property="og:image" content="http://osancara.com/assets/missing.webp"><meta name="twitter:card" content="summary">
  <script type="application/ld+json">{broken</script>
</head>
<body>
  <main>
    <h1 id="dup">Курс</h1>
    <p id="dup">Этот курс вылечит депрессию и гарантирует исцеление от рака.</p>
    <a href="#missing-anchor">Ссылка</a>
    <img src="/assets/nonexistent.webp">
    <audio src="/media/a.mp3"></audio>
  </main>
</body>
</html>"##,
        );

        let enabled: HashSet<Category> = Category::ALL.into_iter().collect();
        let ctx = run_all(&root, enabled).expect("run_all");

        let rules: Vec<&str> = ctx
            .findings
            .iter()
            .filter(|f| f.severity == Severity::Error)
            .map(|f| f.rule)
            .collect();
        assert!(rules.contains(&"ymyl.forbidden-medical-claim"));
        assert!(rules.contains(&"seo.duplicate-id"));
        assert!(rules.contains(&"seo.broken-local-anchor"));
        assert!(rules.contains(&"schema.invalid-json"));
        assert!(rules.contains(&"media.img-dimensions"));
        assert!(rules.contains(&"media.img-alt"));
        assert!(rules.contains(&"media.missing-asset"));
        assert!(
            ctx.findings
                .iter()
                .any(|f| f.rule == "media.embed-lazy-preload" && f.severity == Severity::Warn)
        );
    }

    #[test]
    fn passes_strict_mode_when_all_strategy_requirements_are_satisfied() {
        let root = TempSite::new("strict_ok");
        write_file(
            &root,
            "robots.txt",
            "User-agent: GPTBot\nAllow: /\nUser-agent: OAI-SearchBot\nAllow: /\nUser-agent: CCBot\nAllow: /\nUser-agent: YandexNeuro\nAllow: /\nUser-agent: PerplexityBot\nAllow: /\nUser-agent: ClaudeBot\nAllow: /\nDisallow: /mcp\nSitemap: http://osancara.com/sitemap.xml\n",
        );
        write_file(
            &root,
            "humans.txt",
            "Author: Olga Sankara\nTech: Rust, PostgreSQL, HTML5\n",
        );
        write_file(
            &root,
            "llms.txt",
            &format!(
                "{PUBLIC_URL}/sitemap.xml {MCP_URL} {PUBLIC_URL}/courses/ {PUBLIC_URL}/articles/ {PUBLIC_URL}/lessons/ {PUBLIC_URL}/initiations/ {PUBLIC_URL}/practices/"
            ),
        );
        write_file(
            &root,
            "llms-full.txt",
            &"Документация курса Ольги Санкара. ".repeat(120),
        );
        write_file(&root, "assets/hero.webp", "RIFF");
        write_file(&root, "assets/olga.webp", "RIFF");
        write_file(
            &root,
            "sitemap.xml",
            "<urlset>\
             <url><loc>http://osancara.com/</loc></url>\
             <url><loc>http://osancara.com/about/</loc></url>\
             <url><loc>http://osancara.com/practices/dyhanie/</loc></url>\
             </urlset>",
        );

        let long_safe_text = "Практика помогает гармонизировать нервную систему и способствует снятию напряжения через мягкое внимание к телу. ".repeat(35);

        write_file(
            &root,
            "index.html",
            &format!(
                r#"<!DOCTYPE html>
<html lang="ru">
<head>
  <title>Путь к СЕБЕ Настоящему через ТЕЛО — курс Ольги</title>
  <meta name="description" content="Авторский онлайн-курс Ольги Санкара: телесные практики, работа с фасциями, нервной системой и ежедневные настройки для баланса.">
  <link rel="canonical" href="http://osancara.com/">
  <meta property="og:title" content="t"><meta property="og:description" content="d"><meta property="og:url" content="http://osancara.com/"><meta property="og:image" content="http://osancara.com/assets/hero.webp"><meta name="twitter:card" content="summary">
  <script type="application/ld+json">{{"@context":"https://schema.org","@graph":[{{"@type":"WebSite"}},{{"@type":"Course"}},{{"@type":"Person"}},{{"@type":"Review"}}]}}</script>
</head>
<body>
  <main id="reviews">
    <h1>Путь к себе через тело — телесные практики и баланс</h1>
    <p>Скачай PDF-гайд по 5 практикам в Telegram-бот. {long_safe_text}</p>
    <section><h2>Отзывы участников</h2><p>Реальный отзыв участника о курсе.</p></section>
    <p>Материалы носят образовательный характер и не заменяют врачебную консультацию.</p>
    <div data-breath-timer="4-7-8">Таймер 4-7-8</div>
    <img src="/assets/hero.webp" width="1440" height="960" alt="Закат">
  </main>
</body>
</html>"#
            ),
        );

        write_file(
            &root,
            "about/index.html",
            &format!(
                r#"<!DOCTYPE html>
<html lang="ru">
<head>
  <title>Ольга Санкара — автор курса телесных практик и инициаций</title>
  <meta name="description" content="Биография Ольги Санкара, опыт преодоления выгорания, авторская методика мягкого контакта с телом и реальные отзывы участников.">
  <link rel="canonical" href="http://osancara.com/about/">
  <meta property="og:title" content="t"><meta property="og:description" content="d"><meta property="og:url" content="http://osancara.com/about/"><meta property="og:image" content="http://osancara.com/assets/olga.webp"><meta name="twitter:card" content="summary">
  <script type="application/ld+json">{{"@context":"https://schema.org","@graph":[{{"@type":"BreadcrumbList"}},{{"@type":"ProfilePage","mainEntity":{{"@type":"Person","image":"http://osancara.com/assets/olga.webp","sameAs":["https://t.me/OljCancara","https://youtube.com/@olga"]}}}}]}}</script>
</head>
<body>
  <main>
    <h1>Ольга Санкара — автор телесных практик</h1>
    <img src="/assets/olga.webp" width="600" height="600" alt="Ольга Санкара">
    <p>Принципы методологии и прозрачные границы применимости: практики не заменяют медицинскую консультацию. {long_safe_text}</p>
    <a href="https://t.me/OljCancara">Telegram</a>
  </main>
</body>
</html>"#
            ),
        );

        write_file(
            &root,
            "practices/dyhanie/index.html",
            &format!(
                r#"<!DOCTYPE html>
<html lang="ru">
<head>
  <title>Дыхание 4-7-8 для гармонизации нервной системы и снятия стресса</title>
  <meta name="description" content="Пошаговая практика дыхания 4-7-8 и квадрат 4-4-4-4: помогает гармонизировать нервную систему и вернуть спокойный контакт с телом.">
  <link rel="canonical" href="http://osancara.com/practices/dyhanie/">
  <meta property="og:title" content="t"><meta property="og:description" content="d"><meta property="og:url" content="http://osancara.com/practices/dyhanie/"><meta property="og:image" content="http://osancara.com/assets/hero.webp"><meta name="twitter:card" content="summary">
  <script type="application/ld+json">{{"@context":"https://schema.org","@graph":[{{"@type":"BreadcrumbList"}},{{"@type":"HowTo"}}]}}</script>
</head>
<body>
  <main>
    <h1>Дыхание 4-7-8 для быстрого возврата в баланс</h1>
    <p>Скачай PDF-гайд и {long_safe_text}</p>
    <a href="/practices/">Все практики</a>
    <a href="/about/">Об авторе</a>
    <a href="https://t.me/OljCancara">Telegram</a>
  </main>
</body>
</html>"#
            ),
        );

        let enabled: HashSet<Category> = Category::ALL.into_iter().collect();
        let ctx = run_all(&root, enabled).expect("run_all");

        assert_eq!(
            ctx.total_errors(),
            0,
            "unexpected errors: {:?}",
            ctx.findings
        );
        assert_eq!(
            ctx.total_warnings(),
            0,
            "unexpected warnings: {:?}",
            ctx.findings
        );
    }

    #[test]
    fn flags_shallow_initiation_and_missing_eeat_attribution() {
        let root = TempSite::new("shallow_eeat");
        write_file(
            &root,
            "robots.txt",
            "User-agent: GPTBot\nAllow: /\nSitemap: http://osancara.com/sitemap.xml\n",
        );
        write_file(
            &root,
            "llms.txt",
            "http://osancara.com/sitemap.xml https://olga.hara.center/mcp http://osancara.com/courses/ http://osancara.com/articles/ http://osancara.com/lessons/ http://osancara.com/initiations/ http://osancara.com/practices/",
        );
        write_file(
            &root,
            "sitemap.xml",
            "<urlset><url><loc>http://osancara.com/about/</loc></url><url><loc>http://osancara.com/initiations/test/</loc></url></urlset>",
        );
        write_file(
            &root,
            "about/index.html",
            r#"<!DOCTYPE html>
<html lang="ru">
<head>
  <title>Об авторе курса телесных практик Ольга Санкара</title>
  <meta name="description" content="Короткая страница об авторе курса телесных практик Ольге Санкара без методологии.">
  <link rel="canonical" href="http://osancara.com/about/">
  <meta property="og:title" content="t"><meta property="og:description" content="d"><meta property="og:url" content="http://osancara.com/about/"><meta property="og:image" content="http://osancara.com/assets/hero.webp"><meta name="twitter:card" content="summary">
  <script type="application/ld+json">{"@context":"https://schema.org","@graph":[{"@type":"BreadcrumbList"},{"@type":"ProfilePage","mainEntity":{"@type":"Person","sameAs":["https://t.me/OljCancara"]}}]}</script>
</head>
<body>
  <main>
    <h1>Ольга Санкара — автор телесных практик и курса</h1>
    <p>Ольга делится опытом телесных практик и беседами со студентами курса уже не первый год в спокойном формате. Достаточно сорока слов чтобы пройти базовый минимум но не глубину.</p>
    <p>Добавим ещё немного текста про курс и сопровождение участников чтобы набрать ровно более сорока слов в биографии на странице об авторе.</p>
    <p>Дополнительные предложения для преодоления порога сорок слов и проверки рекомендации глубины раздела.</p>
    <a href="https://t.me/OljCancara">Telegram</a>
  </main>
</body>
</html>"#,
        );
        write_file(
            &root,
            "initiations/test/index.html",
            r#"<!DOCTYPE html>
<html lang="ru">
<head>
  <title>Короткая инициация — курс Ольги Санкара</title>
  <meta name="description" content="Описание короткой инициации для проверки линта глубины контента и ссылки на автора.">
  <link rel="canonical" href="http://osancara.com/initiations/test/">
  <meta property="og:title" content="t"><meta property="og:description" content="d"><meta property="og:url" content="http://osancara.com/initiations/test/"><meta property="og:image" content="http://osancara.com/assets/hero.webp"><meta name="twitter:card" content="summary">
  <script type="application/ld+json">{"@context":"https://schema.org","@graph":[{"@type":"BreadcrumbList"},{"@type":"LearningResource"}]}</script>
</head>
<body>
  <main>
    <h1>Тест</h1>
    <p>Короткое описание инициации без ссылки на страницу об авторе.</p>
    <a href="/initiations/">Все инициации</a>
    <a href="https://t.me/OljCancara">Telegram</a>
  </main>
</body>
</html>"#,
        );

        let enabled: HashSet<Category> = Category::ALL.into_iter().collect();
        let ctx = run_all(&root, enabled).expect("run_all");

        let warn_rules: Vec<&str> = ctx
            .findings
            .iter()
            .filter(|f| f.severity == Severity::Warn)
            .map(|f| f.rule)
            .collect();
        assert!(warn_rules.contains(&"eeat.about-depth"));
        assert!(warn_rules.contains(&"eeat.about-methodology-missing"));
        assert!(warn_rules.contains(&"eeat.author-link-missing"));
        assert!(warn_rules.contains(&"content.initiation-word-depth"));
        assert!(warn_rules.contains(&"content.initiation-h1-short"));
    }

    #[test]
    fn a_failed_directory_entry_aborts_the_scan() {
        let failed = Err(std::io::Error::other("io failure"));
        assert_eq!(
            site_entry(Path::new("."), failed).unwrap_err(),
            "Failed reading dir entry: io failure"
        );
    }

    #[test]
    fn covers_collect_files_skip_dirs_symlinks_and_io_errors() {
        let enabled: HashSet<Category> = Category::ALL.into_iter().collect();
        assert!(run_all(Path::new("/tmp/nonexistent_olga_dir_xyz"), enabled.clone()).is_err());

        let root = TempSite::new("collect_edges");
        write_file(&root, "node_modules/pkg/index.html", "<html></html>");
        write_file(&root, ".hidden/index.html", "<html></html>");
        write_file(&root, "sub/note.txt", "note");
        std::os::unix::fs::symlink("nowhere_target", root.join("dangling_link")).unwrap();

        let mut html_out = Vec::new();
        let mut disk_out = HashSet::new();
        assert!(
            collect_files(
                Path::new("/unrelated/root"),
                &root,
                &mut html_out,
                &mut disk_out
            )
            .is_err()
        );

        collect_files(&root, &root, &mut html_out, &mut disk_out).unwrap();
        assert!(html_out.is_empty());
        assert!(disk_out.contains("sub/note.txt"));

        // Invalid UTF-8 in index.html triggers read_to_string error in run_all
        fs::write(root.join("index.html"), [0xff_u8, 0xfe_u8]).unwrap();
        assert!(run_all(&root, enabled).is_err());
    }
}
