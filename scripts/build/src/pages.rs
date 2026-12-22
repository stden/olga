#[path = "../verified/navigation/indices.rs"]
mod navigation;

use crate::model::layout::{Content, LessonSource, MaterialData, MaterialKind, PracticeMode};
use crate::{
    fallback, list,
    model::{Layouts, Page, PageKind, telegram},
    public_url,
    schema::{self, AuthorDetail, PageLocation, WebPageType},
    text, truncate,
};
use PageKind::*;
use anyhow::{Result, ensure};
use serde_json::{Value, json};
use std::collections::HashSet;

fn hub(site: &Value, kind: PageKind) -> Value {
    let key = kind.section();
    json!({"title":site["pages"][key]["breadcrumb"],"url":public_url(&format!("/{key}/"))})
}

fn standalone(site: &Value, kind: PageKind) -> Result<Page> {
    let info = &site["pages"][kind.section()];
    let parents = if kind == Lessons {
        vec![hub(site, Courses)]
    } else {
        vec![]
    };
    let mut page = Page::new(
        kind,
        info,
        text(&info["title"]),
        text(&info["description"]),
        parents,
    )?;
    let catalog = &site["catalog"];
    let url = page.path.url();
    page.entities = match kind {
        Start => vec![
            schema::web_page(&page, WebPageType::Web),
            schema::how_to(&site["intro"], &page.description),
        ],
        Courses => vec![schema::collection(&page, list(&catalog["courses"]))],
        Lessons => {
            let lessons = [list(&catalog["lessons"]), list(&site["extraCourseLessons"])].concat();
            vec![schema::collection(&page, &lessons)]
        }
        Articles => vec![schema::collection(&page, list(&site["articles"]))],
        Initiations => vec![schema::collection(&page, list(&site["allInitiations"]))],
        Practices => vec![schema::collection(&page, list(&catalog["dailyPractices"]))],
        Quiz => vec![
            schema::author(site, AuthorDetail::Summary),
            json!({
                "@type":"WebApplication","name":text(&site["copy"]["meta"]["quizTitle"]),
                "description":page.description,"url":url,"applicationCategory":"EducationalApplication",
                "operatingSystem":"All","inLanguage":"ru","isAccessibleForFree":true,
                "author":{"@id":public_url("/#author")},"offers":{"@type":"Offer","price":"0","priceCurrency":"RUB"}
            }),
            schema::faq(&site["testFaq"], PageLocation::Subpage),
        ],
        About => {
            page.description = truncate(&schema::bio(site), 158);
            vec![
                json!({"@type":"ProfilePage","url":url,"name":page.title,"mainEntity":schema::author(site, AuthorDetail::Full)}),
            ]
        }
        Faq => vec![schema::faq(&site["faqItems"], PageLocation::Subpage)],
        Contact => vec![schema::web_page(&page, WebPageType::Contact)],
        _ => anyhow::bail!("expected a standalone page, got {kind:?}"),
    };
    Ok(page)
}

fn course(site: &Value, item: &Value) -> Result<Page> {
    let slug = text(&item["slug"]);
    let name = text(&item["title"]);
    let summary = text(&item["summary"]);
    let label = if slug == "koridor-solntsestoyaniya" {
        text(&site["copy"]["meta"]["intensive"])
    } else {
        text(&site["copy"]["meta"]["course"])
    };
    let mut page = Page::new(
        Course,
        item,
        &format!(
            "{name} — {label} {}",
            text(&site["copy"]["author"]["genitive"])
        ),
        &format!("{name}: {summary}"),
        vec![hub(site, Courses)],
    )?;
    let select = |items: &Value| -> Value {
        list(items)
            .iter()
            .filter(|l| l["courseSlug"] == slug)
            .cloned()
            .collect()
    };
    let mut lessons = select(&site["catalog"]["lessons"]);
    if list(&lessons).is_empty() {
        lessons = select(&site["extraCourseLessons"]);
    }
    let reviews = select(&site["reviews"]);
    let faq = &site["courseExtras"][slug]["faq"];
    page.entities = vec![
        schema::course(item, list(&lessons), None),
        schema::author(site, AuthorDetail::Summary),
    ];
    if !list(faq).is_empty() {
        page.entities.push(schema::faq(faq, PageLocation::Subpage));
    }
    page.entities.extend(schema::reviews(site, &reviews));
    page.view = json!({"course":item,"lessons":lessons,"initiations":select(&site["allInitiations"]),"reviews":reviews,"faq":faq});
    Ok(page)
}

fn keywords(site: &Value, first: &[&str], extra: &Value) -> String {
    first
        .iter()
        .copied()
        .chain(list(extra).iter().map(text))
        .chain([text(&site["copy"]["author"]["name"])])
        .collect::<Vec<_>>()
        .join(", ")
}

fn lesson_kind(item: &Value) -> MaterialKind {
    MaterialKind::Lesson(if item.get("lessonNumber").is_some() {
        LessonSource::Inline
    } else {
        LessonSource::Catalog
    })
}

fn lesson(site: &Value, items: &[Value], idx: usize, source: LessonSource) -> Result<Page> {
    let inline = source == LessonSource::Inline;
    let item = &items[idx];
    let slug = text(&item["slug"]);
    let course = &site["courses"][text(&item["courseSlug"])];
    let guide = if inline {
        item
    } else {
        &site["lessonGuides"][slug]
    };
    let name = text(&item["title"]);
    let badge = text(&item["badge"]);
    let program = text(&course["title"]);
    let lead = fallback(&guide["answerFirst"], text(&item["summary"]));
    let full = format!(
        "{name} ({badge}) — {}",
        text(&site["copy"]["meta"]["lessonLabel"])
    );
    let short = format!("{name} — {}", text(&site["copy"]["author"]["name"]));
    let seo = text(&guide["seoTitle"]);
    let title = if inline {
        if !seo.is_empty() && seo.chars().count() <= 75 {
            seo.to_owned()
        } else {
            truncate(&short, 74)
        }
    } else {
        fallback(
            &guide["seoTitle"],
            if full.chars().count() <= 75 {
                &full
            } else {
                &short
            },
        )
        .to_owned()
    };
    let default = if inline {
        format!("{badge}: {name}")
    } else {
        format!("{badge}: {name}. {}", text(&item["summary"]))
    };
    let description = fallback(
        &guide["seoDescription"],
        fallback(&guide["answerFirst"], &default),
    );
    let mut page = Page::new(
        Lesson,
        item,
        &title,
        description,
        vec![course.clone(), hub(site, Lessons)],
    )?;
    let mut tags = vec![text(&item["categoryLabel"])];
    tags.extend(list(&item["tags"]).iter().map(text));
    if inline {
        tags = vec![
            text(&site["copy"]["meta"]["relationshipTag"]),
            text(&site["copy"]["meta"]["riverTag"]),
        ];
    }
    let access = telegram(
        text(&course["telegramUrl"]),
        "text",
        &text(&site["copy"]["meta"]["accessRequest"])
            .replace("{program}", program)
            .replace("{name}", name),
    )?;
    page.view = json!({
        "item":item,"guide":guide,"course":course,"inline":inline,
        "paragraphs":guide["theoryParagraphs"],
        "heading":fallback(&guide["h1Title"],name),"lead":lead,
        "timeRequired":fallback(&guide["timeRequired"],if inline{"PT1H"}else{""}),
        "howTo":guide["howTo"],"access":access,"position":item["lessonNumber"].as_u64().unwrap_or((idx+1) as u64),
        "keywords":keywords(site,&tags,&guide["longTailQueries"])
    });
    Ok(page)
}

fn when_useful(guide: &Value) -> String {
    list(&guide["whenUseful"])
        .iter()
        .map(text)
        .collect::<Vec<_>>()
        .join(", ")
}

fn initiation(site: &Value, item: &Value) -> Result<Page> {
    let catalog = &site["catalog"];
    let slug = text(&item["slug"]);
    let name = text(&item["title"]);
    let meta = text(&item["meta"]);
    let guide = &site["initiationGuides"][slug];
    let group = if item["group"] == "course" {
        text(&site["copy"]["meta"]["courseInitiations"])
    } else {
        text(&site["copy"]["meta"]["spaceInitiations"])
    };
    let mut title = format!(
        "{name} — {}",
        text(&site["copy"]["meta"]["initiationLabel"])
    );
    if title.chars().count() > 75 {
        title = format!(
            "{name} — {}",
            text(&site["copy"]["meta"]["shortInitiation"])
        );
    }
    let default = text(&site["copy"]["meta"]["initiationDescription"])
        .replace("{name}", name)
        .replace("{meta}", meta);
    let desc = fallback(&guide["answerFirst"], &default);
    let mut page = Page::new(Initiation, item, &title, desc, vec![hub(site, Initiations)])?;
    let course = site["courses"]
        .get(text(&item["courseSlug"]))
        .unwrap_or(&catalog["courses"][0]);
    let access = telegram(
        text(&catalog["contact"]["telegramUrl"]),
        "text",
        &text(&site["copy"]["meta"]["initiationRequest"]).replace("{name}", name),
    )?;
    let when = when_useful(guide);
    page.view = json!({"item":item,"guide":guide,"course":course,"group":group,"access":access,
        "paragraphs":guide["howItWorks"],"intro":catalog["initiations"]["spaceIntro"],
        "heading":fallback(&guide["h1Title"],name),"lead":fallback(&guide["answerFirst"],meta),
        "timeRequired":guide["timeRequired"],"keywords":format!("{group}, {meta}, {when}, {}",text(&site["copy"]["author"]["name"]))
    });
    Ok(page)
}

fn practice_kind(item: &Value) -> MaterialKind {
    MaterialKind::Practice(match text(&item["slug"]) {
        "bystryy-vozvrat-v-balans" => PracticeMode::Breathing,
        _ => PracticeMode::Standard,
    })
}

fn practice(site: &Value, item: &Value) -> Result<Page> {
    let slug = text(&item["slug"]);
    let name = text(&item["title"]);
    let summary = text(&item["description"]);
    let guide = &site["practiceGuides"][slug];
    let title = format!("{name} — {}", text(&site["copy"]["meta"]["practiceLabel"]));
    let default = format!("{name}: {summary}");
    let mut page = Page::new(
        Practice,
        item,
        &title,
        fallback(&guide["answerFirst"], &default),
        vec![hub(site, Practices)],
    )?;
    let mut how_to = site["howTo"]
        .get(slug)
        .cloned()
        .unwrap_or_else(|| json!({"totalTime":"PT10M","steps":[{"name":name,"text":summary}]}));
    how_to["name"] = json!(name);
    let when = when_useful(guide);
    page.view = json!({"item":item,"guide":guide,"course":site["catalog"]["courses"][0],
        "paragraphs":guide["whyItWorks"],
        "heading":fallback(&guide["h1Title"],name),"lead":fallback(&guide["answerFirst"],summary),
        "timeRequired":how_to["totalTime"],"howTo":how_to,
        "keywords":format!("{name}, {when}, {}",text(&site["copy"]["author"]["name"]))
    });
    Ok(page)
}

fn has_text(value: &Value) -> bool {
    !text(value).trim().is_empty()
}

// Filter the shared view before selecting sections and numbering steps.
fn retain_rows(view: &mut Value, path: &str, keep: fn(&Value) -> bool) -> bool {
    let Some(rows) = view.pointer_mut(path).and_then(Value::as_array_mut) else {
        return false;
    };
    rows.retain(keep);
    !rows.is_empty()
}

impl From<bool> for Content {
    fn from(present: bool) -> Self {
        if present { Self::Present } else { Self::Empty }
    }
}

fn material_data(kind: MaterialKind, view: &mut Value) -> MaterialData {
    MaterialData {
        kind,
        theory: (retain_rows(view, "/paragraphs", has_text) || has_text(&view["intro"])).into(),
        steps: retain_rows(view, "/howTo/steps", |s| {
            has_text(&s["name"]) || has_text(&s["text"])
        })
        .into(),
        media: has_text(&view["guide"]["media"]["src"]).into(),
        benefits: retain_rows(view, "/guide/benefits", has_text).into(),
        details: retain_rows(view, "/item/details", has_text).into(),
        faq: retain_rows(view, "/guide/faq", |q| {
            has_text(&q["question"]) || has_text(&q["answer"])
        })
        .into(),
        when_useful: retain_rows(view, "/guide/whenUseful", has_text).into(),
    }
}

fn materials(
    site: &Value,
    layouts: &Layouts,
    items: &[Value],
    classify: fn(&Value) -> MaterialKind,
    pages: &mut Vec<Page>,
) -> Result<()> {
    for (idx, item) in items.iter().enumerate() {
        let kind = classify(item);
        let mut page = match kind {
            MaterialKind::Lesson(source) => lesson(site, items, idx, source)?,
            MaterialKind::Initiation => initiation(site, item)?,
            MaterialKind::Practice(_) => practice(site, item)?,
        };
        page.blocks = layouts.plan(material_data(kind, &mut page.view));
        let (prev, next) = navigation::neighbor_indices(idx, items.len());
        page.view["prev"] = json!(prev.map(|i| &items[i]));
        page.view["next"] = json!(next.map(|i| &items[i]));
        page.entities = schema::learning_resource(&page, site, kind);
        pages.push(page);
    }
    Ok(())
}

pub fn generate(site: &Value, layouts: &Layouts) -> Result<Vec<Page>> {
    let catalog = &site["catalog"];
    let mut pages = vec![];
    for kind in [
        Start,
        Courses,
        Lessons,
        Articles,
        Initiations,
        Practices,
        Quiz,
        About,
        Faq,
        Contact,
    ] {
        pages.push(standalone(site, kind).expect("standalone pages have fixed paths"));
        match kind {
            Courses => {
                for item in list(&catalog["courses"]) {
                    pages.push(course(site, item)?);
                }
            }
            Lessons => {
                for items in [&catalog["lessons"], &site["extraCourseLessons"]] {
                    materials(site, layouts, list(items), lesson_kind, &mut pages)?;
                }
            }
            Articles => {
                for item in list(&site["articles"]) {
                    let mut page = Page::new(
                        Article,
                        item,
                        text(&item["title"]),
                        text(&item["summary"]),
                        vec![hub(site, Articles)],
                    )?;
                    page.entities = vec![schema::article(item)];
                    page.view = item.clone();
                    pages.push(page);
                }
            }
            Initiations => materials(
                site,
                layouts,
                list(&site["allInitiations"]),
                |_| MaterialKind::Initiation,
                &mut pages,
            )?,
            Practices => materials(
                site,
                layouts,
                list(&catalog["dailyPractices"]),
                practice_kind,
                &mut pages,
            )?,
            _ => {}
        }
    }
    let mut paths = HashSet::new();
    for page in &pages {
        ensure!(
            paths.insert(page.path.dir()),
            "duplicate page path: {}",
            page.path.dir()
        );
    }
    Ok(pages)
}

#[cfg(test)]
mod tests {
    use super::*;
    use navigation::neighbor_indices;

    #[test]
    fn detail_pages_cannot_be_built_as_standalone_pages() {
        let site = json!({"pages":{"lessons":{"slug":"topic"}}});
        let err = standalone(&site, Lesson).err().unwrap();
        assert!(err.to_string().contains("expected a standalone page"));
        assert!(standalone(&json!({}), Lesson).is_err());
    }

    #[test]
    fn invalid_slugs_stop_generation_for_each_detail_page_kind() {
        let layouts = Layouts::parse(crate::data("page-layouts").unwrap()).unwrap();
        let item = json!({"slug":"../bad"});
        for (site, kind) in [
            (json!({"catalog":{"courses":[item]}}), "Course"),
            (json!({"articles":[item]}), "Article"),
            (json!({"catalog":{"lessons":[item]}}), "Lesson"),
            (json!({"extraCourseLessons":[item]}), "Lesson"),
            (json!({"allInitiations":[item]}), "Initiation"),
            (json!({"catalog":{"dailyPractices":[item]}}), "Practice"),
        ] {
            let err = generate(&site, &layouts).err().unwrap();
            assert_eq!(
                err.to_string(),
                format!(r#"invalid or missing slug for {kind}: "../bad""#)
            );
        }
    }

    #[test]
    fn broken_booking_links_stop_lesson_and_initiation_generation() {
        let layouts = Layouts::parse(crate::data("page-layouts").unwrap()).unwrap();
        let lesson = json!({"slug":"topic","courseSlug":"course"});
        for site in [
            json!({"catalog":{"lessons":[lesson]},"courses":{"course":{"telegramUrl":"invalid"}}}),
            json!({"allInitiations":[{"slug":"session"}],"catalog":{"contact":{"telegramUrl":"invalid"}}}),
        ] {
            let err = generate(&site, &layouts).err().unwrap();
            assert_eq!(err.to_string(), "invalid Telegram URL");
        }
    }

    #[test]
    fn rejects_missing_or_duplicate_detail_routes() {
        let layouts = Layouts::parse(crate::data("page-layouts").unwrap()).unwrap();
        let mut site = json!({"allInitiations": [{"title":"Missing slug"}]});
        let err = generate(&site, &layouts).err().unwrap();
        assert!(err.to_string().contains("missing slug"));
        site["allInitiations"] = json!([]);
        site["catalog"]["dailyPractices"] = json!([{"slug":"same"}, {"slug":"same"}]);
        let err = generate(&site, &layouts).err().unwrap();
        assert_eq!(err.to_string(), "duplicate page path: practices/same");
    }

    #[test]
    fn inline_lesson_falls_back_to_short_title_when_seo_title_is_too_long() {
        let items = [
            json!({"slug":"topic","title":"Занятие","courseSlug":"course","seoTitle":"я".repeat(76)}),
        ];
        let site = json!({"copy":{"author":{"name":"Ольга Санкара"}},"courses":{"course":{"telegramUrl":"https://t.me/course"}}});
        let page = lesson(&site, &items, 0, LessonSource::Inline).unwrap();
        assert_eq!(page.title, "Занятие — Ольга Санкара");
    }

    #[test]
    fn neighbors_are_local_to_each_material_list() {
        let items = ["first", "middle", "last"].map(|slug| json!({"slug":slug,"title":slug}));
        let site = json!({"catalog":{"courses":[{"slug":"course"}]}});
        let mut pages = Vec::new();
        let layouts = Layouts::parse(crate::data("page-layouts").unwrap()).unwrap();
        for group in [&items[..], &items[..1]] {
            materials(&site, &layouts, group, practice_kind, &mut pages).unwrap();
        }
        let links = pages
            .iter()
            .map(|p| {
                (
                    p.view["prev"]["slug"].as_str(),
                    p.view["next"]["slug"].as_str(),
                )
            })
            .collect::<Vec<_>>();
        assert_eq!(
            links,
            [
                (None, Some("middle")),
                (Some("first"), Some("last")),
                (Some("middle"), None),
                (None, None),
            ]
        );
    }

    #[test]
    fn neighbors_handle_empty_and_maximum_lengths() {
        let max = usize::MAX;
        assert_eq!(neighbor_indices(0, 0), (None, None));
        assert_eq!(neighbor_indices(1, 1), (None, None));
        assert_eq!(neighbor_indices(max, max), (None, None));
        assert_eq!(neighbor_indices(max - 1, max), (Some(max - 2), None));
    }

    #[test]
    fn material_data_filters_optional_blocks_in_dsl_order() {
        use crate::model::layout::{Block::*, Entity, Section, plan};
        let layout = [
            Author, Media, Benefits, Theory, HowTo, Related, Faq, Details,
        ];
        let names = |sections: &[Section]| sections.iter().map(|s| s.block).collect::<Vec<_>>();
        let catalog = MaterialKind::Lesson(LessonSource::Catalog);
        assert_eq!(
            names(&plan(&layout, material_data(catalog, &mut json!({})))),
            [Author, Related]
        );
        let mut view = json!({"paragraphs":["Text"],"guide":{"media":{"src":"audio.mp3"}},
            "howTo":{"steps":[{"text":"Step"}]}});
        let inline = material_data(MaterialKind::Lesson(LessonSource::Inline), &mut view);
        assert_eq!(names(&plan(&layout, inline)), [Author, Theory, Related]);
        let mut view = json!({"guide":{"benefits":["Benefit"],"media":{"src":"audio.mp3"},
            "faq":[{"question":"Q","answer":"A"}]},"howTo":{"steps":[{"text":"Step"}]},"item":{"details":["Detail"]}});
        let facts = material_data(catalog, &mut view);
        let sections = plan(&layout, facts);
        let blocks = names(&sections);
        assert_eq!(
            blocks,
            [Author, Media, Benefits, HowTo, Related, Faq, Details]
        );
        assert_eq!(plan(&blocks, facts), sections);
        let anchors: Vec<_> = sections.iter().filter_map(|s| s.anchor).collect();
        assert_eq!(json!(anchors), json!(["benefits", "related", "faq"]));
        assert_eq!(
            sections.iter().filter_map(|s| s.schema).collect::<Vec<_>>(),
            [Entity::Instructions, Entity::FaqPage]
        );
    }
}
