#[path = "../verified/slug.rs"]
mod slug;

use crate::{host, list, origin, public_url, text};
use anyhow::{Context, Result, ensure};
use jsonschema::Validator;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use site_tools::{catalog::call, root};
use std::{collections::BTreeSet, sync::LazyLock};
use url::Url;

#[path = "../verified/layout/blocks.rs"]
pub(crate) mod layout;
pub use layout::Block;

/// A checked DSL document. Only `parse` can construct it.
///
/// ```compile_fail
/// use olga_build::model::Layouts;
/// fn replace_lesson(layouts: &mut Layouts) {
///     layouts.lesson.clear();
/// }
/// ```
pub struct Layouts(RawLayouts);

#[derive(Deserialize)]
struct RawLayouts {
    lesson: Vec<Block>,
    initiation: Vec<Block>,
    practice: Vec<Block>,
}

impl Layouts {
    pub fn parse(raw: Value) -> Result<Self> {
        static VALIDATOR: LazyLock<Validator> = LazyLock::new(|| {
            let schema = include_str!("../../../data/page-layouts.schema.json");
            jsonschema::validator_for(&serde_json::from_str(schema).unwrap()).unwrap()
        });
        VALIDATOR
            .validate(&raw)
            .map_err(|err| anyhow::anyhow!("page-layouts.json{}: {err}", err.instance_path()))?;
        Ok(Self(
            serde_json::from_value(raw).expect("the schema lists the known blocks"),
        ))
    }

    pub(crate) fn plan(&self, facts: layout::MaterialData) -> SectionPlan {
        use layout::MaterialKind;
        let blocks = match facts.kind {
            MaterialKind::Lesson(_) => &self.0.lesson,
            MaterialKind::Initiation => &self.0.initiation,
            MaterialKind::Practice(_) => &self.0.practice,
        };
        SectionPlan(layout::plan(blocks, facts))
    }
}

/// Read-only output of the verified filter, serialized as the original JSON array.
#[derive(Default, Serialize)]
#[serde(transparent)]
pub struct SectionPlan(Vec<layout::Section>);

impl SectionPlan {
    fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn contains(&self, block: Block) -> bool {
        self.0.iter().any(|section| section.block == block)
    }

    pub(crate) fn entities(&self) -> impl Iterator<Item = layout::Entity> + '_ {
        self.0.iter().filter_map(|section| section.schema)
    }
}

mod route {
    include!("../verified/path/route.rs");

    impl<'a> Slug<'a> {
        pub fn parse(value: &'a str) -> anyhow::Result<Self> {
            anyhow::ensure!(
                super::slug::slug_allowed(value.as_bytes()),
                "invalid slug {value:?}"
            );
            Ok(Self(value))
        }
    }
}
use route::Route;
pub use route::{PageKind, Slug};

impl PageKind {
    pub fn section(self) -> &'static str {
        route::section(self)
    }

    pub fn sitemap(self) -> (&'static str, &'static str) {
        match self {
            Self::Courses | Self::Course | Self::Lessons => ("weekly", "0.9"),
            Self::Initiations => ("weekly", "0.8"),
            Self::Initiation | Self::Practice | Self::Faq | Self::Contact => ("monthly", "0.7"),
            _ => ("monthly", "0.8"),
        }
    }
}

impl<'a> Route<'a> {
    fn from_page(kind: PageKind, item: &'a Value) -> Result<Self> {
        let slug = item["slug"].as_str().and_then(|raw| Slug::parse(raw).ok());
        route::resolve(kind, slug)
            .with_context(|| format!("invalid or missing slug for {kind:?}: {}", item["slug"]))
    }
}

#[derive(Debug, Serialize)]
#[serde(transparent)]
pub struct PagePath(String);
impl PagePath {
    fn new(kind: PageKind, item: &Value) -> Result<Self> {
        Ok(Self(route::canonical_path(Route::from_page(kind, item)?)))
    }
    pub fn dir(&self) -> &str {
        &self.0
    }
    pub fn url(&self) -> String {
        public_url(&format!("/{}/", self.0))
    }
}

#[derive(Serialize)]
pub struct Page {
    pub kind: PageKind,
    pub path: PagePath,
    pub title: String,
    pub description: String,
    pub trail: Vec<Value>,
    pub view: Value,
    #[serde(skip_serializing_if = "SectionPlan::is_empty")]
    pub blocks: SectionPlan,
    #[serde(skip)]
    pub entities: Vec<Value>,
}

impl Page {
    pub fn new(
        kind: PageKind,
        item: &Value,
        title: &str,
        description: &str,
        parents: Vec<Value>,
    ) -> Result<Self> {
        let path = PagePath::new(kind, item)?;
        let mut trail = vec![json!({"title":"Главная","url":public_url("/")})];
        trail.extend(parents);
        trail.push(
            json!({"title":item.get("breadcrumb").unwrap_or(&item["title"]),"url":path.url()}),
        );
        Ok(Self {
            kind,
            path,
            title: title.to_owned(),
            description: crate::truncate(description, 158),
            trail,
            entities: Vec::new(),
            blocks: SectionPlan::default(),
            view: json!({}),
        })
    }
}

pub fn telegram(contact: &str, key: &str, value: &str) -> Result<String> {
    let mut url = Url::parse(contact).context("invalid Telegram URL")?;
    let pairs = url
        .query_pairs()
        .filter(|(k, _)| k != key)
        .map(|(k, v)| (k.into_owned(), v.into_owned()))
        .collect::<Vec<_>>();
    url.query_pairs_mut()
        .clear()
        .extend_pairs(pairs)
        .append_pair(key, value);
    Ok(url.into())
}

pub fn load_site(date: &str) -> Result<Value> {
    let mut site = call(root(), "catalog", "loadSiteFromDb", json!([null, origin()]))?;
    ensure!(
        site["publications"].is_array(),
        "site_sections needs an array of publications"
    );
    site["date"] = json!(date);
    site["host"] = json!(host());
    for article in site["articles"]
        .as_array_mut()
        .expect("site.sql returns an array")
    {
        article["pageUrl"] = json!(PagePath::new(PageKind::Article, article)?.url());
    }
    let catalog = site["catalog"].take();
    enrich_catalog(&mut site, catalog)?;
    Ok(site)
}

fn enrich_catalog(site: &mut Value, catalog: Value) -> Result<()> {
    site["zoomMeetings"] = site["courseExtras"]["zoom_meetings"].clone();
    let bot = text(&site["authorProfile"]["telegramBotUrl"]);
    let contact = text(&catalog["contact"]["telegramUrl"]);
    let guide_url = if bot.is_empty() {
        telegram(contact, "text", text(&site["copy"]["meta"]["guideRequest"]))?
    } else {
        telegram(bot, "start", "guide")?
    };
    site["guideUrl"] = json!(guide_url);
    if !site["zoomMeetings"].is_null() {
        site["zoomUrl"] = json!(telegram(
            contact,
            "text",
            text(&site["copy"]["meta"]["zoomRequest"])
        )?);
    }
    let initiations = &catalog["initiations"];
    let mut items = [list(&initiations["course"]), list(&initiations["space"])].concat();
    for item in &mut items {
        let slug = text(&item["slug"]);
        let alt = text(&site["initiationImageAlt"][slug]);
        if !alt.is_empty() {
            item["image"] = json!(format!("/assets/initiation-{slug}-960.avif"));
            item["imageAlt"] = json!(alt);
        }
    }
    site["allInitiations"] = Value::Array(items);
    let known: BTreeSet<_> = list(&site["allInitiations"])
        .iter()
        .map(|x| text(&x["slug"]))
        .collect();
    for lesson in list(&catalog["lessons"]) {
        let slug = text(&lesson["slug"]);
        for extra in list(&site["lessonGuides"][slug]["extraInitiationSlugs"]) {
            ensure!(
                known.contains(text(extra)),
                "Unknown initiation {extra} for {slug}"
            );
        }
    }
    for course in list(&catalog["courses"]) {
        site["courses"][text(&course["slug"])] = course.clone();
    }
    site["reviews"] = list(&site["reviews"])
        .iter()
        .filter(|r| {
            !site["courses"][text(&r["courseSlug"])].is_null()
                && !text(&r["authorName"]).trim().is_empty()
                && !text(&r["body"]).trim().is_empty()
        })
        .cloned()
        .collect();
    for lesson in list(&catalog["lessons"]) {
        site["lessonsByHtmlId"][text(&lesson["htmlId"])] = lesson.clone();
    }
    if let Some(extra) = site["extraCourseLessons"].as_array_mut() {
        for lesson in extra {
            lesson["pageUrl"] = json!(PagePath::new(PageKind::Lesson, lesson)?.url());
        }
    }
    site["catalog"] = catalog;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data;

    #[test]
    fn contact_parameters_are_preserved() {
        let mut site = json!({"copy":{"meta":{"guideRequest":"PDF"}}});
        let catalog = json!({"contact":{"telegramUrl":"https://t.me/author?text=old&ref=home"}});
        enrich_catalog(&mut site, catalog).unwrap();
        let link = Url::parse(text(&site["guideUrl"])).unwrap();
        let pairs = link.query_pairs().collect::<Vec<_>>();
        assert_eq!(pairs.len(), 2);
        assert_eq!(pairs[0].0, "ref");
        assert_eq!(pairs[0].1, "home");
        assert_eq!(pairs[1].0, "text");
        assert!(pairs[1].1.contains("PDF"));
        assert!(site["zoomUrl"].is_null());
    }

    #[test]
    fn invalid_telegram_links_cannot_be_published_for_guides_or_zoom() {
        let contact = json!({"contact":{"telegramUrl":"https://t.me/author"}});
        let broken = json!({"contact":{"telegramUrl":"missing-scheme"}});
        let mut bot = json!({"authorProfile":{"telegramBotUrl":"https://t.me/example_bot"}});
        enrich_catalog(&mut bot, broken.clone()).unwrap();
        assert_eq!(bot["guideUrl"], "https://t.me/example_bot?start=guide");

        for (mut site, catalog) in [
            (json!({}), broken.clone()),
            (
                json!({"authorProfile":{"telegramBotUrl":"missing-scheme"}}),
                contact,
            ),
            (
                json!({"authorProfile":bot["authorProfile"], "courseExtras":{"zoom_meetings":{}}}),
                broken,
            ),
        ] {
            let err = enrich_catalog(&mut site, catalog).unwrap_err();
            assert_eq!(err.to_string(), "invalid Telegram URL");
            assert_eq!(
                err.downcast_ref::<url::ParseError>(),
                Some(&url::ParseError::RelativeUrlWithoutBase)
            );
        }
    }

    #[test]
    fn malformed_extra_lesson_cannot_publish_a_page_url() {
        let mut site = json!({"extraCourseLessons":[{"slug":"../bad"}]});
        let catalog = json!({"contact":{"telegramUrl":"https://t.me/author"}});
        let err = enrich_catalog(&mut site, catalog).unwrap_err();
        assert_eq!(
            err.to_string(),
            r#"invalid or missing slug for Lesson: "../bad""#
        );
        assert!(site["extraCourseLessons"][0].get("pageUrl").is_none());
    }

    #[test]
    fn catalog_pages_resolve_their_navigation_and_schema_to_the_same_urls() {
        let site = load_site("2028-02-29").unwrap();
        let layouts = Layouts::parse(data("page-layouts").unwrap()).unwrap();
        let pages = crate::pages::generate(&site, &layouts).unwrap();
        let lessons = pages.iter().filter(|p| p.kind == PageKind::Lesson);
        let expected =
            list(&site["catalog"]["lessons"]).len() + list(&site["extraCourseLessons"]).len();
        assert!(expected > 0);
        assert_eq!(lessons.clone().count(), expected);
        for page in lessons {
            let url = page.path.url();
            assert_eq!(page.trail.last().unwrap()["url"], url);
            let resource = page
                .entities
                .iter()
                .find(|v| v["@type"] == "LearningResource")
                .unwrap();
            assert_eq!(resource["url"], url);
            assert_eq!(resource["dateModified"], "2028-02-29");
            assert_eq!(resource["@id"], format!("{url}#lesson"));
            assert_eq!(resource["learningResourceType"][0], "Lesson");
        }
    }

    #[test]
    fn only_illustrated_initiations_get_an_image() {
        let mut site = json!({"initiationImageAlt": {"sun": "Солнце над водой"}});
        let catalog = json!({
            "contact":{"telegramUrl":"https://t.me/author"},
            "initiations":{"course":[{"slug":"sun"}],"space":[{"slug":"unillustrated"}]}
        });
        enrich_catalog(&mut site, catalog).unwrap();
        let items = &site["allInitiations"];
        assert_eq!(items[0]["image"], "/assets/initiation-sun-960.avif");
        assert_eq!(items[0]["imageAlt"], "Солнце над водой");
        assert!(items[1].get("image").is_none());
    }

    #[test]
    fn rejects_unknown_initiations_and_keeps_only_complete_reviews_for_known_courses() {
        let catalog = json!({
            "contact":{"telegramUrl":"https://t.me/author"},
            "courses":[{"slug":"course", "title":"Title", "url":"/course/"}],
            "lessons":[{"slug":"lesson", "htmlId":"one"}],
        });
        let review = json!({"courseSlug":"course", "authorName":"Ada", "body":"Text", "createdDate":"2026-01-02"});
        let mut site = json!({
            "lessonGuides":{"lesson":{"extraInitiationSlugs":["missing"]}},
            "reviews":[review,
                {"courseSlug":"unknown", "authorName":"Ada", "body":"Text"},
                {"courseSlug":"course", "authorName":"  ", "body":"Text"},
                {"courseSlug":"course", "authorName":"Ada", "body":" "}
            ]
        });
        let err = enrich_catalog(&mut site, catalog.clone()).unwrap_err();
        assert!(err.to_string().contains("Unknown initiation"));
        site["lessonGuides"] = json!({});
        enrich_catalog(&mut site, catalog).unwrap();
        assert_eq!(site["reviews"], json!([review]));
        let reviews = crate::schema::reviews(&site, &site["reviews"]);
        assert_eq!(reviews[0]["datePublished"], "2026-01-02");
        assert_eq!(reviews[0]["itemReviewed"]["name"], "Title");
        assert_eq!(reviews[0]["author"]["name"], "Ada");
        assert_eq!(reviews[0]["reviewBody"], "Text");
        let undated = crate::schema::reviews(
            &site,
            &json!([{"courseSlug":"course", "authorName":"Ada", "body":"Text"}]),
        );
        assert!(undated[0].get("datePublished").is_none());
    }

    #[test]
    fn route_payloads_are_validated_only_for_detail_pages() {
        let item = json!({"slug":"topic-1"});
        let lesson = Route::from_page(PageKind::Lesson, &item).unwrap();
        assert!(matches!(lesson, Route::Lesson(_)));
        assert_eq!(route::canonical_path(lesson), "lessons/topic-1");

        let invalid = json!({"slug":"../about"});
        assert!(Route::from_page(PageKind::Lesson, &invalid).is_err());
        let hub = Route::from_page(PageKind::Lessons, &invalid).unwrap();
        assert!(matches!(hub, Route::Lessons));
        assert_eq!(route::canonical_path(hub), "lessons");
    }

    #[test]
    fn canonical_paths_distinguish_all_route_identities() {
        use PageKind::*;
        let mut paths = BTreeSet::new();
        for (kind, section) in [
            (Start, "start"),
            (Courses, "courses"),
            (Lessons, "lessons"),
            (Articles, "articles"),
            (Initiations, "initiations"),
            (Practices, "practices"),
            (Quiz, "test-sistemy-tela"),
            (About, "about"),
            (Faq, "faq"),
            (Contact, "contact"),
        ] {
            assert_eq!(kind.section(), section);
            assert_eq!(json!(kind), section);
            let path = PagePath::new(kind, &json!({"slug":"ignored"})).unwrap();
            assert_eq!(path.dir(), section);
            assert!(paths.insert(path.url()));
        }
        for (kind, section) in [
            (Course, "courses"),
            (Lesson, "lessons"),
            (Article, "articles"),
            (Initiation, "initiations"),
            (Practice, "practices"),
        ] {
            assert_eq!(kind.section(), section);
            assert!(PagePath::new(kind, &json!({})).is_err());
            assert!(PagePath::new(kind, &json!({"slug":"../about"})).is_err());
            for slug in ["a", "a-1", "contact"] {
                let path = PagePath::new(kind, &json!({"slug":slug})).unwrap();
                assert_eq!(path.dir(), format!("{section}/{slug}"));
                assert_eq!(path.url(), public_url(&format!("/{section}/{slug}/")));
                assert!(paths.insert(path.url()));
            }
        }
    }

    #[test]
    fn paths_have_a_single_validated_slug() {
        for value in [
            "", "/", "../data", "..", "a/b", "a?b", "C:\\tmp", "a_b", "у", "A", "a\n",
        ] {
            assert!(Slug::parse(value).is_err());
        }
        let path = PagePath::new(PageKind::Lesson, &json!({"slug":"topic-1"})).unwrap();
        assert_eq!(path.dir(), "lessons/topic-1");
    }
    #[test]
    fn layouts_reject_missing_duplicate_or_misspelled_blocks() {
        let valid = data("page-layouts").unwrap();
        Layouts::parse(valid.clone()).unwrap();
        for change in [json!("theorry"), valid["lesson"][1].clone(), Value::Null] {
            let mut raw = valid.clone();
            if change.is_null() {
                raw["lesson"].as_array_mut().unwrap().remove(0);
            } else {
                raw["lesson"][0] = change;
            }
            assert!(Layouts::parse(raw).is_err());
        }
    }
}
