use std::fs;

use crate::model::{Category, LintContext, MCP_URL, PUBLIC_URL};

const AI_CRAWLERS: &[&str] = &[
    "GPTBot",
    "OAI-SearchBot",
    "CCBot",
    "YandexNeuro",
    "PerplexityBot",
    "ClaudeBot",
];

const REQUIRED_LLMS_LINKS: &[&str] = &[
    "/sitemap.xml",
    "/courses/",
    "/articles/",
    "/lessons/",
    "/initiations/",
    "/practices/",
];

pub fn check(ctx: &mut LintContext) {
    // 1. robots.txt checks
    let robots_path = ctx.root_dir.join("robots.txt");
    match fs::read_to_string(&robots_path) {
        Ok(robots) => {
            if robots.contains(&format!("Sitemap: {PUBLIC_URL}/sitemap.xml"))
                && robots.contains("Disallow: /mcp")
            {
                ctx.pass(Category::Geo);
            } else {
                ctx.error(
                    Category::Geo,
                    "geo.robots-base",
                    "robots.txt",
                    "robots.txt должен содержать Sitemap и Disallow: /mcp.",
                );
            }

            let robots_lower = robots.to_ascii_lowercase();
            let missing_bots: Vec<&str> = AI_CRAWLERS
                .iter()
                .copied()
                .filter(|bot| !robots_lower.contains(&bot.to_ascii_lowercase()))
                .collect();
            if missing_bots.is_empty() {
                ctx.pass(Category::Geo);
            } else {
                ctx.warn(
                    Category::Geo,
                    "geo.robots-ai-bots",
                    "robots.txt",
                    format!(
                        "Рекомендация GEO: явно указать User-agent Allow: / для AI-ботов ({}).",
                        missing_bots.join(", ")
                    ),
                );
            }
        }
        Err(_) => {
            ctx.error(
                Category::Geo,
                "geo.robots-missing",
                "robots.txt",
                "Файл robots.txt не найден.",
            );
        }
    }

    // 2. llms.txt checks
    let llms_path = ctx.root_dir.join("llms.txt");
    match fs::read_to_string(&llms_path) {
        Ok(llms) => {
            let missing_refs: Vec<String> = REQUIRED_LLMS_LINKS
                .iter()
                .map(|path| format!("{PUBLIC_URL}{path}"))
                .chain([MCP_URL.to_owned()])
                .filter(|url| !llms.contains(url))
                .collect();
            if missing_refs.is_empty() {
                ctx.pass(Category::Geo);
            } else {
                ctx.error(
                    Category::Geo,
                    "geo.llms-links",
                    "llms.txt",
                    format!("В llms.txt отсутствуют ссылки: {}", missing_refs.join(", ")),
                );
            }
        }
        Err(_) => {
            ctx.error(
                Category::Geo,
                "geo.llms-missing",
                "llms.txt",
                "Файл llms.txt не найден.",
            );
        }
    }

    // 3. llms-full.txt check (GEO roadmap)
    let llms_full_path = ctx.root_dir.join("llms-full.txt");
    match fs::read_to_string(&llms_full_path) {
        Ok(content) if content.chars().count() >= 2000 => ctx.pass(Category::Geo),
        Ok(_) => ctx.warn(
            Category::Geo,
            "geo.llms-full-short",
            "llms-full.txt",
            "Файл llms-full.txt слишком короткий (< 2000 символов) для полного индекса ИИ.",
        ),
        Err(_) => ctx.warn(
            Category::Geo,
            "geo.llms-full-missing",
            "llms-full.txt",
            "Рекомендация GEO: генерировать полный корпус /llms-full.txt из PostgreSQL для нейросетей.",
        ),
    }

    // 4. humans.txt check
    let humans_path = ctx.root_dir.join("humans.txt");
    match fs::read_to_string(&humans_path) {
        Ok(content) if !content.trim().is_empty() => ctx.pass(Category::Geo),
        _ => ctx.warn(
            Category::Geo,
            "geo.humans-missing",
            "humans.txt",
            "Рекомендация траста: добавить файл /humans.txt (авторство и команда сайта).",
        ),
    }

    // 5. Interactive GEO tool (4-7-8 breathing timer / body-system quiz)
    let has_interactive_tool = ctx.pages.iter().any(|p| {
        p.rel_path.starts_with("tools/")
            || p.html.contains("data-breath-timer")
            || p.html.contains("data-body-quiz")
    });
    if has_interactive_tool {
        ctx.pass(Category::Geo);
    } else {
        ctx.warn(
            Category::Geo,
            "geo.interactive-tool-missing",
            "practices/bystryy-vozvrat-v-balans/index.html",
            "Рекомендация GEO: добавить на сайт интерактивный инструмент (таймер дыхания 4-7-8 или тест систем тела) для повышения цитируемости ИИ.",
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{PageInfo, PageKind, ParsedHtml};
    use crate::test_support::TempSite;
    use std::collections::HashSet;

    fn stub_page(rel_path: &str, html: &str) -> PageInfo {
        PageInfo {
            rel_path: rel_path.to_string(),
            canonical_expected: String::new(),
            kind: PageKind::Other,
            html: html.to_string(),
            doc: ParsedHtml::default(),
            parsed_json_ld: Vec::new(),
        }
    }

    #[test]
    fn covers_missing_geo_files_and_interactive_tool_variants() {
        let root = TempSite::new("missing_all");
        let mut ctx = root.context(Category::Geo, Vec::new());
        check(&mut ctx);
        let rules: HashSet<&str> = ctx.findings.iter().map(|f| f.rule).collect();
        assert!(rules.contains("geo.robots-missing"));
        assert!(rules.contains("geo.llms-missing"));
        assert!(rules.contains("geo.llms-full-missing"));
        assert!(rules.contains("geo.humans-missing"));
        assert!(rules.contains("geo.interactive-tool-missing"));

        // Incomplete robots.txt (has Sitemap, missing Disallow: /mcp), incomplete llms.txt, short llms-full.txt, blank humans.txt, tools/ page
        fs::write(
            root.join("robots.txt"),
            format!("Sitemap: {PUBLIC_URL}/sitemap.xml\n"),
        )
        .unwrap();
        fs::write(root.join("llms.txt"), "partial").unwrap();
        fs::write(root.join("llms-full.txt"), "short").unwrap();
        fs::write(root.join("humans.txt"), "   \n").unwrap();

        let mut ctx2 = root.context(
            Category::Geo,
            vec![stub_page("tools/breath/index.html", "<div>tool</div>")],
        );
        check(&mut ctx2);
        let rules2: HashSet<&str> = ctx2.findings.iter().map(|f| f.rule).collect();
        assert!(rules2.contains("geo.robots-base"));
        assert!(rules2.contains("geo.llms-links"));
        assert!(
            ctx2.findings
                .iter()
                .any(|f| f.message.contains("/articles/"))
        );
        assert!(rules2.contains("geo.llms-full-short"));
        assert!(rules2.contains("geo.humans-missing"));
        assert!(!rules2.contains("geo.interactive-tool-missing"));

        // robots.txt without Sitemap at all + data-body-quiz interactive tool detection
        fs::write(root.join("robots.txt"), "User-agent: *\n").unwrap();
        let mut ctx3 = root.context(
            Category::Geo,
            vec![stub_page("index.html", "<div data-body-quiz=\"1\"></div>")],
        );
        check(&mut ctx3);
        let rules3: HashSet<&str> = ctx3.findings.iter().map(|f| f.rule).collect();
        assert!(rules3.contains("geo.robots-base"));
        assert!(!rules3.contains("geo.interactive-tool-missing"));
    }
}
