use std::collections::BTreeMap;

use crate::json::JsonValue;
use crate::model::{Category, LintContext, PageKind};

fn collect_persons(values: &[Result<JsonValue, String>]) -> Vec<&BTreeMap<String, JsonValue>> {
    let mut out = Vec::new();
    for val in values.iter().flatten() {
        val.collect_objects_with_type("Person", &mut out);
    }
    out
}

pub fn check(ctx: &mut LintContext) {
    let mut has_reviews_anywhere = false;
    let mut has_lead_magnet_home = false;
    let mut has_lead_magnet_practice = false;

    for i in 0..ctx.pages.len() {
        let rel = ctx.pages[i].rel_path.clone();
        let kind = ctx.pages[i].kind;
        let main_words = ctx.pages[i].doc.main_word_count;
        let text_lower = ctx.pages[i].doc.full_text_lower.clone();

        if text_lower.contains("отзыв")
            && (ctx.pages[i].html.contains("id=\"reviews\"")
                || ctx.pages[i].html.contains("review"))
        {
            has_reviews_anywhere = true;
        }
        if kind == PageKind::Home
            && (text_lower.contains("pdf")
                || text_lower.contains("гайд")
                || text_lower.contains("telegram-бот"))
        {
            has_lead_magnet_home = true;
        }
        if kind == PageKind::PracticeDetail
            && (text_lower.contains("pdf")
                || text_lower.contains("гайд")
                || text_lower.contains("t.me/"))
        {
            has_lead_magnet_practice = true;
        }

        if matches!(
            kind,
            PageKind::LessonDetail
                | PageKind::InitiationDetail
                | PageKind::PracticeDetail
                | PageKind::CourseDetail
                | PageKind::ArticleDetail
                | PageKind::About
        ) {
            let has_contact_link = ctx.pages[i]
                .doc
                .anchors
                .iter()
                .any(|a| a.href.contains("t.me/") || a.href.starts_with("/contact"));
            if has_contact_link {
                ctx.pass(Category::Eeat);
            } else {
                ctx.error(
                    Category::Eeat,
                    "eeat.contact-link-missing",
                    &rel,
                    "Страница должна содержать ссылку для связи (@OljCancara или /contact/).",
                );
            }
        }

        if matches!(
            kind,
            PageKind::LessonDetail
                | PageKind::InitiationDetail
                | PageKind::PracticeDetail
                | PageKind::CourseDetail
                | PageKind::ArticleDetail
        ) {
            let has_author_link = ctx.pages[i]
                .doc
                .anchors
                .iter()
                .any(|a| a.href == "/about" || a.href.starts_with("/about/"));
            if has_author_link {
                ctx.pass(Category::Eeat);
            } else {
                ctx.warn(
                    Category::Eeat,
                    "eeat.author-link-missing",
                    &rel,
                    "Рекомендация E-E-A-T: добавить явную ссылку на страницу автора (/about/) на детальной странице.",
                );
            }
        }

        if kind == PageKind::About {
            if main_words >= 150 {
                ctx.pass(Category::Eeat);
            } else if main_words >= 40 {
                ctx.warn(
                    Category::Eeat,
                    "eeat.about-depth",
                    &rel,
                    format!("Рекомендация E-E-A-T: расширить раздел об авторе, методологии и прозрачности до >= 150 слов (сейчас {main_words})."),
                );
            } else {
                ctx.error(
                    Category::Eeat,
                    "eeat.about-bio-thin",
                    &rel,
                    format!("Биография автора на /about/ слишком короткая ({main_words} слов, минимум 40)."),
                );
            }

            let has_methodology =
                text_lower.contains("методолог") || text_lower.contains("принцип");
            let has_transparency = text_lower.contains("прозрачн")
                || text_lower.contains("не заменяет")
                || text_lower.contains("не заменяют");
            if has_methodology && has_transparency {
                ctx.pass(Category::Eeat);
            } else {
                ctx.warn(
                    Category::Eeat,
                    "eeat.about-methodology-missing",
                    &rel,
                    "Рекомендация E-E-A-T/YMYL: раскрыть на /about/ принципы методологии и прозрачные границы применимости практик.",
                );
            }

            let has_author_photo = ctx.pages[i]
                .doc
                .imgs
                .iter()
                .any(|img| !img.src.is_empty() && !img.src.contains("sunset-hero"));
            if has_author_photo {
                ctx.pass(Category::Eeat);
            } else {
                ctx.warn(
                    Category::Eeat,
                    "eeat.author-photo-missing",
                    &rel,
                    "Рекомендация E-E-A-T: добавить реальное портретное фото автора на страницу /about/.",
                );
            }

            let parsed_ld = ctx.pages[i].parsed_json_ld.clone();
            let persons = collect_persons(&parsed_ld);
            let same_as_count = persons
                .iter()
                .filter_map(|p| p.get("sameAs").and_then(JsonValue::as_array))
                .map(|arr| arr.len())
                .max()
                .unwrap_or(0);
            let has_person_image = persons.iter().any(|p| p.contains_key("image"));

            if !has_person_image {
                ctx.warn(
                    Category::Eeat,
                    "eeat.person-image-missing",
                    &rel,
                    "Рекомендация E-E-A-T: указать поле image у Person в JSON-LD на /about/.",
                );
            } else {
                ctx.pass(Category::Eeat);
            }

            if same_as_count < 2 {
                ctx.warn(
                    Category::Eeat,
                    "eeat.person-sameas-few",
                    &rel,
                    format!("Рекомендация E-E-A-T: расширить Person.sameAs на /about/ до >= 2 верифицируемых профилей (сейчас {same_as_count})."),
                );
            } else {
                ctx.pass(Category::Eeat);
            }
        }
    }

    if has_reviews_anywhere {
        ctx.pass(Category::Eeat);
    } else {
        ctx.warn(
            Category::Eeat,
            "eeat.reviews-missing",
            "index.html",
            "Рекомендация E-E-A-T: добавить блок реальных отзывов/кейсов участников на главную и страницы курсов.",
        );
    }

    if has_lead_magnet_home && has_lead_magnet_practice {
        ctx.pass(Category::Eeat);
    } else {
        ctx.warn(
            Category::Eeat,
            "eeat.lead-magnet-missing",
            "index.html",
            "Рекомендация воронки: оформить PDF-гайд по 5 ежедневным практикам / выдачу через Telegram-бот.",
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::linters::make_page;
    use crate::test_support::context;

    #[test]
    fn articles_identify_the_author_and_offer_contact() {
        let mut ctx = context(
            Category::Eeat,
            vec![make_page("articles/topic/index.html", "<main>Текст</main>")],
        );
        check(&mut ctx);
        let rules = ctx.rule_ids();
        assert!(rules.contains("eeat.contact-link-missing"));
        assert!(rules.contains("eeat.author-link-missing"));
    }

    #[test]
    fn covers_thin_about_missing_contact_and_lead_magnet_variants() {
        let pages = vec![
            // Home with telegram-бот keyword (no pdf) + review class
            make_page(
                "index.html",
                r#"<body><main><div class="review-card">Отзыв участника</div><p>Наш Telegram-бот доступен.</p></main></body>"#,
            ),
            // Thin /about/ (<40 words), missing contact link, sunset-hero image only, methodology present without transparency, invalid JSON-LD
            make_page(
                "about/index.html",
                r#"<head><script type="application/ld+json">{invalid</script></head>
                <body><main>
                    <p>Короткая методология автора.</p>
                    <img>
                    <img src="/assets/sunset-hero.webp" width="100" height="80" alt="">
                </main></body>"#,
            ),
            // Detail page with /contact/ link and exact /about link, plus PracticeDetail with t.me/ link
            make_page(
                "courses/c1/index.html",
                r#"<body><main><a href="/contact/">Контакт</a><a href="/about">Автор</a></main></body>"#,
            ),
            make_page(
                "practices/p1/index.html",
                r#"<body><main><p>Подпишись на гайд</p><a href="/contact/">Контакт</a><a href="/about/">Автор</a></main></body>"#,
            ),
            // Practice with t.me/ in visible text
            make_page(
                "practices/p2/index.html",
                r#"<body><main><p>Канал t.me/OljCancara</p><a href="https://t.me/OljCancara">TG</a><a href="/about/">Автор</a></main></body>"#,
            ),
            // Home with гайд keyword
            make_page(
                "index.html",
                r#"<body><main><p>Бесплатный гайд и отзыв без маркера.</p></main></body>"#,
            ),
        ];

        let mut ctx = context(Category::Eeat, pages);
        check(&mut ctx);

        let rules = ctx.rule_ids();
        assert!(rules.contains("eeat.contact-link-missing"));
        assert!(rules.contains("eeat.about-bio-thin"));
        assert!(rules.contains("eeat.about-methodology-missing"));
        assert!(rules.contains("eeat.author-photo-missing"));
        assert!(rules.contains("eeat.person-image-missing"));
        assert!(rules.contains("eeat.person-sameas-few"));
        assert!(!rules.contains("eeat.reviews-missing"));
        assert!(!rules.contains("eeat.lead-magnet-missing"));

        // Also cover transparency variants ("не заменяет") and home lead magnet without practice lead magnet
        let bio_long =
            "Ольга развивает методологию бережного внимания, которая не заменяет врача. "
                .repeat(20);
        let mut ctx2 = context(
            Category::Eeat,
            vec![
                make_page(
                    "index.html",
                    "<body><main><p>Скачайте PDF</p></main></body>",
                ),
                make_page(
                    "about/index.html",
                    format!(
                        "<body><main><p>{bio_long}</p><a href=\"/contact/\">Контакт</a></main></body>"
                    ),
                ),
            ],
        );
        check(&mut ctx2);
        let rules2 = ctx2.rule_ids();
        assert!(!rules2.contains("eeat.about-methodology-missing"));
        assert!(rules2.contains("eeat.lead-magnet-missing"));
    }
}
