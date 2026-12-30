use std::collections::HashSet;
use std::fs;

use crate::model::{Category, LintContext, PUBLIC_URL};

const LEGACY_PREFIXES: &[&str] = &[
    "/lessons/lesson-",
    "/lessons/urok-",
    "/initiations/initiation-",
    "/initiations/space-",
];

fn extract_sitemap_locs(xml: &str) -> Vec<String> {
    let mut locs = Vec::new();
    let mut pos = 0;
    while let Some(start_rel) = xml[pos..].find("<loc>") {
        let content_start = pos + start_rel + 5;
        let Some(end_rel) = xml[content_start..].find("</loc>") else {
            break;
        };
        locs.push(
            xml[content_start..content_start + end_rel]
                .trim()
                .to_string(),
        );
        pos = content_start + end_rel + 6;
    }
    locs
}

pub fn check(ctx: &mut LintContext) {
    let mut page_urls = HashSet::new();

    for i in 0..ctx.pages.len() {
        let rel = ctx.pages[i].rel_path.clone();
        let expected_canonical = ctx.pages[i].canonical_expected.clone();
        page_urls.insert(expected_canonical.clone());

        let lang = ctx.pages[i].doc.html_lang.clone();
        if lang.eq_ignore_ascii_case("ru") {
            ctx.pass(Category::Seo);
        } else {
            ctx.error(
                Category::Seo,
                "seo.html-lang",
                &rel,
                format!("Ожидался lang=\"ru\", найдено \"{lang}\"."),
            );
        }

        let h1_count = ctx.pages[i].doc.h1s.len();
        if h1_count == 1 {
            ctx.pass(Category::Seo);
        } else {
            ctx.error(
                Category::Seo,
                "seo.single-h1",
                &rel,
                format!("На странице должен быть ровно 1 <h1> (найдено {h1_count})."),
            );
        }

        let title = ctx.pages[i].doc.title.clone();
        if title.trim().is_empty() {
            ctx.error(
                Category::Seo,
                "seo.title-missing",
                &rel,
                "Пустой или отсутствующий <title>.",
            );
        } else {
            ctx.pass(Category::Seo);
            let title_chars = title.chars().count();
            if !(30..=75).contains(&title_chars) {
                ctx.warn(
                    Category::Seo,
                    "seo.title-length",
                    &rel,
                    format!(
                        "Длина <title> ({title_chars} симв.) вне оптимального диапазона 30–75."
                    ),
                );
            } else {
                ctx.pass(Category::Seo);
            }
        }

        let desc = ctx.pages[i]
            .doc
            .meta_name("description")
            .unwrap_or("")
            .trim()
            .to_string();
        if desc.is_empty() {
            ctx.error(
                Category::Seo,
                "seo.description-missing",
                &rel,
                "Пустой или отсутствующий <meta name=\"description\">.",
            );
        } else {
            ctx.pass(Category::Seo);
            let desc_chars = desc.chars().count();
            if !(70..=175).contains(&desc_chars) {
                ctx.warn(
                    Category::Seo,
                    "seo.description-length",
                    &rel,
                    format!("Длина meta description ({desc_chars} симв.) вне оптимального диапазона 70–175."),
                );
            } else {
                ctx.pass(Category::Seo);
            }
        }

        let canonical = ctx.pages[i]
            .doc
            .link_href("canonical")
            .unwrap_or("")
            .to_string();
        if canonical == expected_canonical {
            ctx.pass(Category::Seo);
        } else {
            ctx.error(
                Category::Seo,
                "seo.canonical-mismatch",
                &rel,
                format!(
                    "Canonical \"{canonical}\" не совпадает с ожидаемым \"{expected_canonical}\"."
                ),
            );
        }

        if LEGACY_PREFIXES.iter().any(|p| canonical.contains(p)) {
            ctx.error(
                Category::Seo,
                "seo.legacy-canonical-slug",
                &rel,
                format!("Canonical использует устаревший не-ЧПУ слаг: {canonical}"),
            );
        } else {
            ctx.pass(Category::Seo);
        }

        let has_og = ctx.pages[i].doc.meta_property("og:title").is_some()
            && ctx.pages[i].doc.meta_property("og:description").is_some()
            && ctx.pages[i].doc.meta_property("og:url").is_some()
            && ctx.pages[i].doc.meta_property("og:image").is_some()
            && ctx.pages[i].doc.meta_name("twitter:card").is_some();
        if has_og {
            ctx.pass(Category::Seo);
        } else {
            ctx.error(
                Category::Seo,
                "seo.og-twitter-meta",
                &rel,
                "Отсутствуют обязательные Open Graph (og:title/description/url/image) или twitter:card метатеги.",
            );
        }

        let dup_ids: Vec<(String, usize)> = ctx.pages[i]
            .doc
            .ids
            .iter()
            .filter(|(_, count)| **count > 1)
            .map(|(k, v)| (k.clone(), *v))
            .collect();
        if dup_ids.is_empty() {
            ctx.pass(Category::Seo);
        } else {
            for (id, count) in dup_ids {
                ctx.error(
                    Category::Seo,
                    "seo.duplicate-id",
                    &rel,
                    format!("Дублирующийся id=\"{id}\" ({count} раза)."),
                );
            }
        }

        if !ctx.pages[i].doc.has_inline_style_attr && !ctx.pages[i].doc.has_inline_event_attr {
            ctx.pass(Category::Seo);
        } else {
            ctx.error(
                Category::Seo,
                "seo.csp-inline-attrs",
                &rel,
                "Обнаружены запрещённые CSP инлайн-атрибуты style= или on*=.",
            );
        }

        let broken_hashes: Vec<String> = ctx.pages[i]
            .doc
            .anchors
            .iter()
            .filter_map(|a| a.href.strip_prefix('#'))
            .filter(|id| !id.is_empty() && !ctx.pages[i].doc.ids.contains_key(*id))
            .map(ToString::to_string)
            .collect();
        if broken_hashes.is_empty() {
            ctx.pass(Category::Seo);
        } else {
            for broken in broken_hashes {
                ctx.error(
                    Category::Seo,
                    "seo.broken-local-anchor",
                    &rel,
                    format!("Битая локальная якорная ссылка href=\"#{broken}\"."),
                );
            }
        }
    }

    // Check sitemap.xml parity
    let sitemap_path = ctx.root_dir.join("sitemap.xml");
    match fs::read_to_string(&sitemap_path) {
        Ok(xml) => {
            let locs = extract_sitemap_locs(&xml);
            if locs.is_empty() {
                ctx.error(
                    Category::Seo,
                    "seo.sitemap-empty",
                    "sitemap.xml",
                    "В sitemap.xml не найдено ни одного <loc>.",
                );
                return;
            }
            ctx.pass(Category::Seo);

            let loc_set: HashSet<String> = locs.iter().cloned().collect();
            for url in &locs {
                if LEGACY_PREFIXES.iter().any(|p| url.contains(p)) {
                    ctx.error(
                        Category::Seo,
                        "seo.sitemap-legacy-url",
                        "sitemap.xml",
                        format!("В sitemap.xml найден устаревший адрес: {url}"),
                    );
                }
                if let Some(path_part) = url.strip_prefix(PUBLIC_URL) {
                    let rel_disk = if path_part == "/" || path_part.is_empty() {
                        "index.html".to_string()
                    } else {
                        format!("{}/index.html", path_part.trim_matches('/'))
                    };
                    if !ctx.disk_files.contains(&rel_disk) {
                        ctx.error(
                            Category::Seo,
                            "seo.sitemap-missing-file",
                            "sitemap.xml",
                            format!("URL {url} из sitemap.xml не имеет файла {rel_disk} на диске."),
                        );
                    }
                }
            }
            for page_url in &page_urls {
                if !loc_set.contains(page_url) {
                    ctx.warn(
                        Category::Seo,
                        "seo.page-missing-from-sitemap",
                        "sitemap.xml",
                        format!("Страница {page_url} отсутствует в sitemap.xml."),
                    );
                }
            }
        }
        Err(_) => {
            ctx.error(
                Category::Seo,
                "seo.sitemap-missing",
                "sitemap.xml",
                "Файл sitemap.xml не найден.",
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::linters::make_page;
    use crate::test_support::TempSite;

    #[test]
    fn covers_extract_sitemap_locs_unclosed_tag() {
        let locs = extract_sitemap_locs("<url><loc>http://osancara.com/</loc><loc>unclosed");
        assert_eq!(locs, vec!["http://osancara.com/"]);
    }

    #[test]
    fn covers_all_page_level_seo_rules_and_og_short_circuits() {
        let root = TempSite::new("page_rules");
        // Missing sitemap.xml branch is also exercised here
        let pages = vec![
            // Wrong lang, 0 h1, missing title, missing desc, canonical mismatch + legacy slug, missing og:title, inline style, empty '#' + valid + broken anchor
            make_page(
                "index.html",
                r##"<html lang="en"><head>
                    <link rel="canonical" href="http://osancara.com/lessons/lesson-1/">
                </head><body>
                    <div id="ok" style="color:red"></div>
                    <a href="#">Empty</a><a href="#ok">Ok</a><a href="#missing">Bad</a><a href="/about/">Ext</a>
                </body></html>"##,
            ),
            // Short title, short desc, 2 h1s, missing og:description, inline onclick
            make_page(
                "about/index.html",
                r#"<html lang="ru"><head>
                    <title>Короткий</title>
                    <meta name="description" content="Короткое описание">
                    <link rel="canonical" href="http://osancara.com/about/">
                    <meta property="og:title" content="t">
                </head><body>
                    <h1>Один</h1><h1>Два</h1>
                    <button onclick="go()">Кнопка</button>
                </body></html>"#,
            ),
            // Overlong title (>75), overlong desc (>175), missing og:url
            make_page(
                "faq/index.html",
                format!(
                    r#"<html lang="ru"><head>
                        <title>{}</title>
                        <meta name="description" content="{}">
                        <link rel="canonical" href="http://osancara.com/faq/">
                        <meta property="og:title" content="t">
                        <meta property="og:description" content="d">
                    </head><body><h1>FAQ</h1></body></html>"#,
                    "А".repeat(80),
                    "Б".repeat(180)
                ),
            ),
            // Missing og:image
            make_page(
                "contact/index.html",
                r#"<html lang="ru"><head>
                    <title>Достаточно длинный заголовок страницы контактов</title>
                    <meta name="description" content="Достаточно длинное мета-описание страницы контактов для прохождения проверки длины.">
                    <link rel="canonical" href="http://osancara.com/contact/">
                    <meta property="og:title" content="t">
                    <meta property="og:description" content="d">
                    <meta property="og:url" content="http://osancara.com/contact/">
                </head><body><h1>Контакты</h1></body></html>"#,
            ),
            // Missing twitter:card
            make_page(
                "start/index.html",
                r#"<html lang="ru"><head>
                    <title>Достаточно длинный заголовок стартовой страницы</title>
                    <meta name="description" content="Достаточно длинное мета-описание стартовой страницы для прохождения проверки длины.">
                    <link rel="canonical" href="http://osancara.com/start/">
                    <meta property="og:title" content="t">
                    <meta property="og:description" content="d">
                    <meta property="og:url" content="http://osancara.com/start/">
                    <meta property="og:image" content="http://osancara.com/assets/h.webp">
                </head><body><h1>Старт</h1></body></html>"#,
            ),
        ];

        let mut ctx = root.context(Category::Seo, pages);
        check(&mut ctx);

        let rules = ctx.rule_ids();
        for expected in [
            "seo.html-lang",
            "seo.single-h1",
            "seo.title-missing",
            "seo.title-length",
            "seo.description-missing",
            "seo.description-length",
            "seo.canonical-mismatch",
            "seo.legacy-canonical-slug",
            "seo.og-twitter-meta",
            "seo.csp-inline-attrs",
            "seo.broken-local-anchor",
            "seo.sitemap-missing",
        ] {
            assert!(rules.contains(expected));
        }
    }

    #[test]
    fn covers_empty_and_mismatched_sitemap_cases() {
        let root = TempSite::new("sitemap_cases");
        fs::write(root.join("sitemap.xml"), "<urlset></urlset>").unwrap();
        let mut ctx_empty = root.context(Category::Seo, Vec::new());
        check(&mut ctx_empty);
        assert!(
            ctx_empty
                .findings
                .iter()
                .any(|f| f.rule == "seo.sitemap-empty")
        );

        fs::write(
            root.join("sitemap.xml"),
            "<urlset>\
                <url><loc>http://osancara.com</loc></url>\
                <url><loc>http://osancara.com/lessons/lesson-old/</loc></url>\
                <url><loc>https://external.example/page/</loc></url>\
            </urlset>",
        )
        .unwrap();
        let pages = vec![make_page(
            "about/index.html",
            r#"<html lang="ru"><head>
                <title>Достаточно длинный заголовок страницы об авторе</title>
                <meta name="description" content="Достаточно длинное мета-описание страницы об авторе для прохождения проверки длины.">
                <link rel="canonical" href="http://osancara.com/about/">
                <meta property="og:title" content="t"><meta property="og:description" content="d"><meta property="og:url" content="http://osancara.com/about/"><meta property="og:image" content="http://osancara.com/assets/h.webp"><meta name="twitter:card" content="summary">
            </head><body><h1>Об авторе</h1></body></html>"#,
        )];
        let mut ctx = root.context(Category::Seo, pages);
        check(&mut ctx);

        let rules = ctx.rule_ids();
        assert!(rules.contains("seo.sitemap-legacy-url"));
        assert!(rules.contains("seo.sitemap-missing-file"));
        assert!(rules.contains("seo.page-missing-from-sitemap"));
    }
}
