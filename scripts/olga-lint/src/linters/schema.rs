use std::collections::BTreeMap;

use crate::json::JsonValue;
use crate::model::{Category, LintContext, PageKind};

fn has_type_any(values: &[JsonValue], target: &str) -> bool {
    values.iter().any(|v| v.has_type(target))
}

fn collect_all_of_type<'a>(
    values: &'a [JsonValue],
    target: &str,
) -> Vec<&'a BTreeMap<String, JsonValue>> {
    let mut out = Vec::new();
    for v in values {
        v.collect_objects_with_type(target, &mut out);
    }
    out
}

pub fn check(ctx: &mut LintContext) {
    for i in 0..ctx.pages.len() {
        let rel = ctx.pages[i].rel_path.clone();
        let kind = ctx.pages[i].kind;
        let blocks = ctx.pages[i].parsed_json_ld.clone();

        if blocks.is_empty() {
            ctx.error(
                Category::Schema,
                "schema.missing-json-ld",
                &rel,
                "Отсутствует <script type=\"application/ld+json\">.",
            );
            continue;
        }

        let mut valid_docs = Vec::new();
        for res in blocks {
            match res {
                Ok(val) => {
                    if val.get("@context").and_then(JsonValue::as_str) == Some("https://schema.org")
                    {
                        ctx.pass(Category::Schema);
                        valid_docs.push(val);
                    } else {
                        ctx.error(
                            Category::Schema,
                            "schema.context",
                            &rel,
                            "JSON-LD должен указывать \"@context\": \"https://schema.org\".",
                        );
                    }
                }
                Err(err) => {
                    ctx.error(
                        Category::Schema,
                        "schema.invalid-json",
                        &rel,
                        format!("Невалидный JSON-LD: {err}"),
                    );
                }
            }
        }

        if valid_docs.is_empty() {
            continue;
        }

        if kind != PageKind::Home {
            if has_type_any(&valid_docs, "BreadcrumbList") {
                ctx.pass(Category::Schema);
            } else {
                ctx.error(
                    Category::Schema,
                    "schema.breadcrumbs-missing",
                    &rel,
                    "Подстраница должна содержать разметку BreadcrumbList.",
                );
            }
        }

        match kind {
            PageKind::Home => {
                for req_type in ["WebSite", "Course", "Person"] {
                    if has_type_any(&valid_docs, req_type) {
                        ctx.pass(Category::Schema);
                    } else {
                        ctx.error(
                            Category::Schema,
                            "schema.home-required-type",
                            &rel,
                            format!(
                                "На главной странице отсутствует разметка Schema.org {req_type}."
                            ),
                        );
                    }
                }
                if !has_type_any(&valid_docs, "Review") {
                    ctx.warn(
                        Category::Schema,
                        "schema.missing-review",
                        &rel,
                        "Рекомендация стратегии: добавить разметку Review Schema для реальных отзывов на главной.",
                    );
                } else {
                    ctx.pass(Category::Schema);
                }
            }
            PageKind::ArticlesHub | PageKind::ArticleDetail => {
                let expected = if kind == PageKind::ArticlesHub {
                    "CollectionPage"
                } else {
                    "Article"
                };
                if has_type_any(&valid_docs, expected) {
                    ctx.pass(Category::Schema);
                } else {
                    ctx.error(
                        Category::Schema,
                        "schema.article-type",
                        &rel,
                        format!("Для этой страницы нужна разметка Schema.org {expected}."),
                    );
                }
            }
            PageKind::CourseDetail => {
                if has_type_any(&valid_docs, "Course") {
                    ctx.pass(Category::Schema);
                } else {
                    ctx.error(
                        Category::Schema,
                        "schema.course-missing",
                        &rel,
                        "Страница курса должна содержать Schema.org Course.",
                    );
                }
                if !has_type_any(&valid_docs, "Review") {
                    ctx.warn(
                        Category::Schema,
                        "schema.missing-review",
                        &rel,
                        "Рекомендация стратегии: добавить Review Schema для отзывов на странице курса.",
                    );
                } else {
                    ctx.pass(Category::Schema);
                }
            }
            PageKind::LessonDetail => {
                let mut lessons = collect_all_of_type(&valid_docs, "LearningResource");
                lessons.extend(collect_all_of_type(&valid_docs, "Lesson"));
                if lessons.is_empty() {
                    ctx.error(
                        Category::Schema,
                        "schema.lesson-missing",
                        &rel,
                        "Страница урока должна содержать LearningResource или Lesson.",
                    );
                } else {
                    ctx.pass(Category::Schema);
                    let has_duration = lessons.iter().any(|o| o.contains_key("timeRequired"));
                    let has_dates = lessons
                        .iter()
                        .any(|o| o.contains_key("dateModified") || o.contains_key("datePublished"));
                    if !has_duration {
                        ctx.warn(
                            Category::Schema,
                            "schema.lesson-duration",
                            &rel,
                            "Рекомендация стратегии: указать timeRequired (продолжительность) в Schema урока.",
                        );
                    } else {
                        ctx.pass(Category::Schema);
                    }
                    if !has_dates {
                        ctx.warn(
                            Category::Schema,
                            "schema.lesson-date",
                            &rel,
                            "Рекомендация стратегии: указать dateModified/datePublished в Schema урока.",
                        );
                    } else {
                        ctx.pass(Category::Schema);
                    }
                }
            }
            PageKind::PracticeDetail => {
                if !has_type_any(&valid_docs, "HowTo") {
                    ctx.warn(
                        Category::Schema,
                        "schema.practice-howto",
                        &rel,
                        "Рекомендация стратегии (GEO): добавить HowTo Schema с пошаговыми HowToStep для практики.",
                    );
                } else {
                    ctx.pass(Category::Schema);
                }
            }
            PageKind::About => {
                for req_type in ["ProfilePage", "Person"] {
                    if has_type_any(&valid_docs, req_type) {
                        ctx.pass(Category::Schema);
                    } else {
                        ctx.error(
                            Category::Schema,
                            "schema.about-required-type",
                            &rel,
                            format!("На /about/ отсутствует Schema.org {req_type}."),
                        );
                    }
                }
            }
            PageKind::Faq => {
                if has_type_any(&valid_docs, "FAQPage") {
                    ctx.pass(Category::Schema);
                } else {
                    ctx.error(
                        Category::Schema,
                        "schema.faq-missing",
                        &rel,
                        "Страница /faq/ должна содержать разметку FAQPage.",
                    );
                }
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::json::parse_json;
    use crate::model::{PageInfo, ParsedHtml};
    use crate::test_support::context;

    fn page_with_ld(rel_path: &str, blocks: Vec<&str>) -> PageInfo {
        let kind = PageKind::from_rel_path(rel_path);
        let parsed_json_ld = blocks.into_iter().map(parse_json).collect();
        PageInfo {
            rel_path: rel_path.to_string(),
            canonical_expected: kind.expected_canonical_url(rel_path),
            kind,
            html: String::new(),
            doc: ParsedHtml::default(),
            parsed_json_ld,
        }
    }

    #[test]
    fn article_hub_and_detail_require_their_own_schema_types() {
        let article = r#"{"@context":"https://schema.org","@graph":[{"@type":"BreadcrumbList"},{"@type":"Article"}]}"#;
        let hub = r#"{"@context":"https://schema.org","@graph":[{"@type":"BreadcrumbList"},{"@type":"CollectionPage"}]}"#;
        for (path, valid, invalid) in [
            ("articles/index.html", hub, article),
            ("articles/topic/index.html", article, hub),
        ] {
            let mut good = context(Category::Schema, vec![page_with_ld(path, vec![valid])]);
            check(&mut good);
            assert!(good.findings.is_empty(), "{path}");
            let mut bad = context(Category::Schema, vec![page_with_ld(path, vec![invalid])]);
            check(&mut bad);
            assert_eq!(bad.total_errors(), 1, "{path}");
            assert_eq!(bad.findings[0].rule, "schema.article-type");
        }
    }

    #[test]
    fn covers_all_schema_rules_and_page_kinds() {
        let pages = vec![
            // No JSON-LD at all
            page_with_ld("contact/index.html", vec![]),
            // Wrong @context and invalid JSON -> valid_docs empty
            page_with_ld(
                "start/index.html",
                vec![r#"{"@context":"https://example.com"}"#, "{bad"],
            ),
            // Home missing required types & Review
            page_with_ld(
                "index.html",
                vec![r#"{"@context":"https://schema.org","@type":"Thing"}"#],
            ),
            // CourseDetail missing BreadcrumbList, Course, Review
            page_with_ld(
                "courses/c1/index.html",
                vec![r#"{"@context":"https://schema.org","@type":"Thing"}"#],
            ),
            // CourseDetail passing all checks
            page_with_ld(
                "courses/c2/index.html",
                vec![
                    r#"{"@context":"https://schema.org","@graph":[{"@type":"BreadcrumbList"},{"@type":"Course"},{"@type":"Review"}]}"#,
                ],
            ),
            // LessonDetail missing LearningResource / Lesson
            page_with_ld(
                "lessons/l1/index.html",
                vec![r#"{"@context":"https://schema.org","@type":"BreadcrumbList"}"#],
            ),
            // LessonDetail with LearningResource missing timeRequired and dates
            page_with_ld(
                "lessons/l2/index.html",
                vec![
                    r#"{"@context":"https://schema.org","@graph":[{"@type":"BreadcrumbList"},{"@type":"LearningResource"}]}"#,
                ],
            ),
            // LessonDetail with Lesson + timeRequired + dateModified
            page_with_ld(
                "lessons/l3/index.html",
                vec![
                    r#"{"@context":"https://schema.org","@graph":[{"@type":"BreadcrumbList"},{"@type":"Lesson","timeRequired":"PT15M","dateModified":"2026-01-01"}]}"#,
                ],
            ),
            // LessonDetail with LearningResource + timeRequired + datePublished
            page_with_ld(
                "lessons/l4/index.html",
                vec![
                    r#"{"@context":"https://schema.org","@graph":[{"@type":"BreadcrumbList"},{"@type":"LearningResource","timeRequired":"PT10M","datePublished":"2026-01-01"}]}"#,
                ],
            ),
            // PracticeDetail missing HowTo
            page_with_ld(
                "practices/p1/index.html",
                vec![r#"{"@context":"https://schema.org","@type":"BreadcrumbList"}"#],
            ),
            // About missing ProfilePage and Person
            page_with_ld(
                "about/index.html",
                vec![r#"{"@context":"https://schema.org","@type":"BreadcrumbList"}"#],
            ),
            // Faq missing FAQPage, and second Faq-like check via PageKind::Faq
            page_with_ld(
                "faq/index.html",
                vec![r#"{"@context":"https://schema.org","@type":"BreadcrumbList"}"#],
            ),
        ];

        let mut ctx = context(Category::Schema, pages);
        check(&mut ctx);

        let rules = ctx.rule_ids();
        for expected in [
            "schema.missing-json-ld",
            "schema.context",
            "schema.invalid-json",
            "schema.breadcrumbs-missing",
            "schema.home-required-type",
            "schema.missing-review",
            "schema.course-missing",
            "schema.lesson-missing",
            "schema.lesson-duration",
            "schema.lesson-date",
            "schema.practice-howto",
            "schema.about-required-type",
            "schema.faq-missing",
        ] {
            assert!(rules.contains(expected));
        }

        // Also cover FAQPage passing branch
        let mut faq_ok_ctx = context(
            Category::Schema,
            vec![page_with_ld(
                "faq/index.html",
                vec![
                    r#"{"@context":"https://schema.org","@graph":[{"@type":"BreadcrumbList"},{"@type":"FAQPage"}]}"#,
                ],
            )],
        );
        check(&mut faq_ok_ctx);
        assert!(faq_ok_ctx.findings.is_empty());
    }
}
