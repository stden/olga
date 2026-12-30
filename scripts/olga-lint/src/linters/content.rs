use crate::model::{Category, LintContext, PageKind};

fn is_bare_index_heading(h1: &str) -> bool {
    let lower = h1.trim().to_lowercase();
    for prefix in ["урок ", "инициация ", "практика ", "статья "] {
        if let Some(rest) = lower.strip_prefix(prefix) {
            return !rest.is_empty() && rest.chars().all(|c| c.is_ascii_digit() || c == '.');
        }
    }
    false
}

pub fn check(ctx: &mut LintContext) {
    for i in 0..ctx.pages.len() {
        let kind = ctx.pages[i].kind;
        let (min_words, depth_rule, depth_goal, h1_rule) = match kind {
            PageKind::ArticleDetail => (
                300,
                "content.article-word-depth",
                "текст статьи до 300+ слов",
                "content.article-h1-short",
            ),
            PageKind::LessonDetail => (
                300,
                "content.lesson-word-depth",
                "текстовую расшифровку урока до 300–500 слов",
                "content.lesson-h1-short",
            ),
            PageKind::InitiationDetail => (
                200,
                "content.initiation-word-depth",
                "описание инициации до 200+ слов",
                "content.initiation-h1-short",
            ),
            PageKind::PracticeDetail => (
                200,
                "content.practice-word-depth",
                "описание практики до 200+ слов",
                "content.practice-h1-short",
            ),
            _ => continue,
        };

        let rel = ctx.pages[i].rel_path.clone();
        let h1 = ctx.pages[i].doc.h1s.first().cloned().unwrap_or_default();
        if !h1.is_empty() && !is_bare_index_heading(&h1) {
            ctx.pass(Category::Content);
        } else {
            ctx.error(
                Category::Content,
                "content.bare-h1",
                &rel,
                format!("H1 должен содержать осмысленный ключ темы, а не пустую/номерную заглушку (\"{h1}\")."),
            );
        }

        let words = ctx.pages[i].doc.main_word_count;
        if words >= 15 {
            ctx.pass(Category::Content);
        } else {
            ctx.error(
                Category::Content,
                "content.empty-stub",
                &rel,
                format!("Страница выглядит как пустая заглушка ({words} слов)."),
            );
        }

        let has_hub_or_course_link = ctx.pages[i].doc.anchors.iter().any(|a| {
            if kind == PageKind::ArticleDetail {
                return a.href == "/articles/";
            }
            a.href.starts_with("/courses/")
                || a.href == "/lessons/"
                || a.href == "/initiations/"
                || a.href == "/practices/"
        });
        if has_hub_or_course_link {
            ctx.pass(Category::Content);
        } else {
            ctx.error(
                Category::Content,
                "content.hub-link-missing",
                &rel,
                "Детальная страница должна ссылаться на курс или родительский хаб.",
            );
        }

        if words < min_words {
            ctx.warn(
                Category::Content,
                depth_rule,
                &rel,
                format!("Стратегическая цель: расширить {depth_goal} (сейчас {words} слов)."),
            );
        } else {
            ctx.pass(Category::Content);
        }

        if kind == PageKind::LessonDetail {
            let has_benefits_heading = ctx.pages[i].doc.headings_lower.iter().any(|h| {
                h.contains("что вы получите") || h.contains("что даёт") || h.contains("результат")
            });
            if !has_benefits_heading {
                ctx.warn(
                    Category::Content,
                    "content.lesson-benefits-section",
                    &rel,
                    "Рекомендация контента: добавить явный блок «Что вы получите» с 3–4 конкретными результатами.",
                );
            } else {
                ctx.pass(Category::Content);
            }
        }

        let h1_len = h1.chars().count();
        if h1_len < 18 {
            ctx.warn(
                Category::Content,
                h1_rule,
                &rel,
                format!("Короткий H1 ({h1_len} симв.) — усилить ключевым Long-tail запросом."),
            );
        } else {
            ctx.pass(Category::Content);
        }

        if kind == PageKind::LessonDetail {
            let mentions_initiation = ctx.pages[i].doc.main_lower.contains("инициац");
            let has_initiation_link = ctx.pages[i]
                .doc
                .anchors
                .iter()
                .any(|a| a.href.starts_with("/initiations/"));
            if mentions_initiation && !has_initiation_link {
                ctx.warn(
                    Category::Content,
                    "content.lesson-initiation-crosslink",
                    &rel,
                    "В тексте упоминается инициация, но нет ссылки на /initiations/*.",
                );
            } else if has_initiation_link {
                ctx.pass(Category::Content);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::linters::make_page;
    use crate::test_support::context;

    #[test]
    fn articles_need_a_description_and_a_link_to_the_series() {
        let mut ctx = context(
            Category::Content,
            vec![
                make_page(
                    "articles/topic/index.html",
                    r#"<main><h1>Статья 1</h1><a href="/lessons/">Уроки</a></main>"#,
                ),
                make_page(
                    "articles/other/index.html",
                    format!(
                        r#"<main><h1>От наблюдения к выбору</h1><p>{}</p><a href="/articles/">Статьи</a></main>"#,
                        "Слово ".repeat(295)
                    ),
                ),
            ],
        );
        check(&mut ctx);
        assert_eq!(
            ctx.findings.iter().map(|f| f.rule).collect::<Vec<_>>(),
            [
                "content.bare-h1",
                "content.empty-stub",
                "content.hub-link-missing",
                "content.article-word-depth",
                "content.article-h1-short"
            ]
        );
    }

    #[test]
    fn covers_bare_heading_detector_and_all_detail_content_rules() {
        assert!(is_bare_index_heading("Урок 1.2"));
        assert!(is_bare_index_heading("Инициация 7"));
        assert!(is_bare_index_heading("Практика 3"));
        assert!(!is_bare_index_heading("Урок мягкого дыхания"));
        assert!(!is_bare_index_heading("Произвольный заголовок"));

        let deep_text =
            "Спокойная телесная настройка помогает мягко отслеживать дыхание и опору стоп. "
                .repeat(35);
        let initiation = |slug: &str, heading: &str, words: usize| {
            // Count the two-word heading and the hub link in the total.
            let body = "Слово ".repeat(words - 3);
            make_page(
                format!("initiations/{slug}/index.html"),
                format!(
                    r#"<main><h1>{heading}</h1><p>{body}</p><a href="/initiations/">Хаб</a></main>"#
                ),
            )
        };

        let pages = vec![
            // Non-detail page skipped
            make_page("index.html", "<main><h1>Главная</h1></main>"),
            // Shallow lesson with bare h1, <15 words, missing hub link, mentions инициация without /initiations/ link
            make_page(
                "lessons/l1/index.html",
                "<main><h1>Урок 1</h1><p>Короткая инициация тела.</p></main>",
            ),
            // Deep lesson passing all checks: >=300 words, benefits heading ("что даёт"), long h1, /courses/ link + /initiations/ link
            make_page(
                "lessons/l2/index.html",
                format!(
                    "<main><h1>Глубокая настройка дыхания и фасциального баланса</h1>\
                     <h2>Что даёт эта практика</h2>\
                     <p>Эта инициация внимания: {deep_text}</p>\
                     <a href=\"/courses/base/\">Курс</a>\
                     <a href=\"/initiations/i1/\">Инициация</a></main>"
                ),
            ),
            // Lesson with "результат" heading, /lessons/ link, no initiation mention or link
            make_page(
                "lessons/l3/index.html",
                format!(
                    "<main><h1>Работа с опорой тела и вниманием</h1>\
                     <h2>Результат занятия</h2>\
                     <p>{deep_text}</p>\
                     <a href=\"/lessons/\">Все уроки</a></main>"
                ),
            ),
            // Lesson with "что вы получите" heading
            make_page(
                "lessons/l4/index.html",
                format!(
                    "<main><h1>Мягкое освобождение плечевого пояса</h1>\
                     <h2>Что вы получите</h2>\
                     <p>{deep_text}</p>\
                     <a href=\"/lessons/\">Все уроки</a></main>"
                ),
            ),
            // Immediately below and at the 18-character and 200-word thresholds
            initiation("i1", "Внутренний баланс", 199),
            initiation("i2", "Внутренний баланс!", 200),
            // Shallow PracticeDetail with short H1 and <200 words
            make_page(
                "practices/p1/index.html",
                "<main><h1>Дыхание</h1><p>Короткий текст практики на двадцать слов для проверки предупреждения о недостаточной глубине описания практики на странице сайта.</p><a href=\"/practices/\">Все практики</a></main>",
            ),
        ];

        let mut ctx = context(Category::Content, pages);
        check(&mut ctx);

        let rules: Vec<_> = ctx.findings.iter().map(|f| f.rule).collect();
        assert_eq!(
            rules,
            [
                "content.bare-h1",
                "content.empty-stub",
                "content.hub-link-missing",
                "content.lesson-word-depth",
                "content.lesson-benefits-section",
                "content.lesson-h1-short",
                "content.lesson-initiation-crosslink",
                "content.initiation-word-depth",
                "content.initiation-h1-short",
                "content.practice-word-depth",
                "content.practice-h1-short",
            ]
        );
    }
}
