//! Schema.org entities derived from the same data and block order as the visible pages.
use crate::{
    HERO, fallback, list,
    model::{
        Page,
        layout::{Entity, MaterialKind},
    },
    public_url, text,
};
use serde_json::{Value, json};

pub enum AuthorDetail {
    Summary,
    Full,
}

pub enum PageLocation {
    Home,
    Subpage,
}

#[derive(serde::Serialize)]
pub enum WebPageType {
    #[serde(rename = "WebPage")]
    Web,
    #[serde(rename = "CollectionPage")]
    Collection,
    #[serde(rename = "ContactPage")]
    Contact,
}

fn reference(fragment: &str) -> Value {
    json!({"@id":public_url(&format!("/#{fragment}"))})
}

pub fn author(site: &Value, detail: AuthorDetail) -> Value {
    let profile = &site["authorProfile"];
    let catalog = &site["catalog"];
    let contact = &catalog["contact"]["telegramUrl"];
    let mut same_as = Vec::new();
    for url in std::iter::once(contact).chain(list(&profile["extraSameAs"])) {
        if !text(url).is_empty() && !same_as.contains(&url) {
            same_as.push(url);
        }
    }
    let mut record = json!({"@type":"Person","@id":reference("author")["@id"],"name":site["copy"]["author"]["name"],
        "alternateName":catalog["author"]["name"],"url":public_url("/about/")});
    if !text(&profile["jobTitle"]).is_empty() {
        record["jobTitle"] = profile["jobTitle"].clone();
    }
    if !list(&profile["knowsAbout"]).is_empty() {
        record["knowsAbout"] = profile["knowsAbout"].clone();
    }
    if let Some(photo) = profile["authorPhoto"].as_str().filter(|s| !s.is_empty()) {
        record["image"] = json!(public_url(photo));
    }
    record["sameAs"] = json!(same_as);
    record["contactPoint"] = json!({"@type":"ContactPoint","contactType":text(&site["copy"]["meta"]["contactType"]),"url":contact,"availableLanguage":["ru"]});
    match detail {
        AuthorDetail::Summary => {}
        AuthorDetail::Full => {
            record["publishingPrinciples"] = json!(public_url("/about/"));
            let mut publications = site["publications"].clone();
            for entry in publications.as_array_mut().into_iter().flatten() {
                entry["url"] = json!(public_url(text(&entry["url"])));
            }
            record["subjectOf"] = publications;
            record["description"] = json!(bio(site));
        }
    }
    record
}

pub fn bio(site: &Value) -> String {
    list(&site["catalog"]["author"]["bio"])
        .iter()
        .map(text)
        .collect::<Vec<_>>()
        .join(" ")
}

pub fn faq(items: &Value, location: PageLocation) -> Value {
    let mut entity = json!({"@type":"FAQPage"});
    match location {
        PageLocation::Home => entity["@id"] = reference("faq")["@id"].clone(),
        PageLocation::Subpage => {}
    }
    entity["mainEntity"]=list(items).iter().map(|q|json!({
        "@type":"Question","name":q["question"],"acceptedAnswer":{"@type":"Answer","text":q["answer"]}
    })).collect();
    entity
}

pub fn how_to(guide: &Value, description: &str) -> Value {
    let steps: Value = list(&guide["steps"])
        .iter()
        .enumerate()
        .map(|(index, step)| {
            json!({
                "@type":"HowToStep","position":index+1,"name":step["name"],"text":step["text"]
            })
        })
        .collect();
    json!({"@type":"HowTo","name":guide["name"],"description":fallback(&guide["description"],description),
        "totalTime":fallback(&guide["totalTime"],"PT10M"),"inLanguage":"ru","step":steps})
}

pub fn reviews(site: &Value, items: &Value) -> Vec<Value> {
    list(items)
        .iter()
        .map(|review| {
            let course = &site["courses"][text(&review["courseSlug"])];
            let mut entity =
                json!({"@type":"Review","author":{"@type":"Person","name":review["authorName"]}});
            if !text(&review["createdDate"]).is_empty() {
                entity["datePublished"] = review["createdDate"].clone();
            }
            entity["reviewBody"] = review["body"].clone();
            entity["itemReviewed"] =
                json!({"@type":"Course","name":course["title"],"url":course["url"]});
            entity
        })
        .collect()
}

fn item_list(items: &[Value], location: PageLocation, name: &str) -> Value {
    let mut entity = json!({"@type":"ItemList"});
    match location {
        PageLocation::Home => {
            entity["@id"] = reference("lessons-list")["@id"].clone();
            entity["name"] = json!(name);
        }
        PageLocation::Subpage => {}
    }
    entity["numberOfItems"] = json!(items.len());
    entity["itemListElement"] = items
        .iter()
        .enumerate()
        .map(|(i, item)| {
            json!({
                "@type":"ListItem","position":i+1,"name":item["title"],
                "url":item.get("pageUrl").unwrap_or(&item["url"])
            })
        })
        .collect();
    entity
}

pub fn web_page(page: &Page, kind: WebPageType) -> Value {
    json!({"@type":kind,"name":page.title,"description":page.description,"url":page.path.url(),"inLanguage":"ru"})
}

pub fn collection(page: &Page, items: &[Value]) -> Value {
    let mut entity = web_page(page, WebPageType::Collection);
    entity["mainEntity"] = item_list(items, PageLocation::Subpage, "");
    entity
}

pub fn article(item: &Value) -> Value {
    let sources: Vec<_> = list(&item["links"])
        .iter()
        .map(|link| public_url(text(&link["url"])))
        .collect();
    json!({
        "@type":"Article", "url":item["pageUrl"], "headline":item["title"],
        "description":item["summary"], "inLanguage":"ru", "articleSection":item["topic"],
        "image":public_url(text(&item["image"])),
        "isBasedOn":sources, "isAccessibleForFree":true
    })
}

pub fn course(item: &Value, lessons: &[Value], part: Option<&str>) -> Value {
    let id = if item["slug"] == "cherez-telo" {
        public_url("/#course")
    } else {
        format!("{}#course", text(&item["url"]))
    };
    let mut entity = json!({"@type":"Course","@id":id,"name":item["title"],"description":item["summary"],
        "url":item["url"],"inLanguage":"ru"});
    if part.is_none() {
        entity["image"] = json!(public_url(HERO));
    }
    entity["provider"] = reference("author");
    if let Some(id) = part {
        entity["hasPart"] = json!({"@id":id});
        return entity;
    }
    let hours = if lessons.is_empty() { 6 } else { lessons.len() };
    entity["hasCourseInstance"] = json!({"@type":"CourseInstance","courseMode":"online",
        "courseWorkload":format!("PT{hours}H"),"instructor":reference("author")});
    if !lessons.is_empty() {
        entity["syllabusSections"]=lessons.iter().map(|lesson|json!({
            "@type":"Syllabus","name":format!("{}: {}",text(&lesson["badge"]),text(&lesson["title"])),
            "description":fallback(&lesson["answerFirst"],text(&lesson["summary"])),
            "url":lesson["pageUrl"]
        })).collect();
    }
    entity
}

pub(crate) fn learning_resource(page: &Page, site: &Value, kind: MaterialKind) -> Vec<Value> {
    let view = &page.view;
    let item = &view["item"];
    let guide = &view["guide"];
    let url = page.path.url();
    let (fragment, resource_type) = match kind {
        MaterialKind::Lesson(_) => ("lesson", json!(["Lesson", item["badge"]])),
        MaterialKind::Initiation => (
            "initiation",
            json!(text(&site["copy"]["meta"]["initiationType"])),
        ),
        MaterialKind::Practice(_) => (
            "practice",
            json!(text(&site["copy"]["meta"]["practiceType"])),
        ),
    };
    let id = format!("{url}#{fragment}");
    let parent = course(&view["course"], &[], Some(&id));
    let mut entity = json!({"@type":"LearningResource","@id":id,"name":view["heading"]});
    if matches!(kind, MaterialKind::Lesson(_)) {
        entity["alternateName"] = json!(format!(
            "{}: {}",
            text(&item["badge"]),
            text(&item["title"])
        ));
    }
    entity["description"] = view["lead"].clone();
    entity["url"] = json!(url);
    entity["inLanguage"] = json!("ru");
    entity["learningResourceType"] = resource_type;
    if let Some(position) = view.get("position") {
        entity["position"] = position.clone();
    }
    if !text(&view["timeRequired"]).is_empty() {
        entity["timeRequired"] = view["timeRequired"].clone();
    }
    entity["datePublished"] = json!("2026-12-04");
    entity["dateModified"] = site["date"].clone();
    entity["keywords"] = view["keywords"].clone();
    entity["author"] = reference("author");
    entity["isPartOf"] = json!({"@id":parent["@id"]});
    entity["image"] = match item["image"].as_str() {
        Some(path) if kind == MaterialKind::Initiation => json!(public_url(path)),
        _ => json!(public_url(HERO)),
    };
    let mut graph = vec![author(site, AuthorDetail::Summary), parent, entity];
    for entity in page.blocks.entities() {
        graph.push(match entity {
            Entity::Instructions => how_to(&view["howTo"], text(&view["lead"])),
            Entity::FaqPage => faq(&guide["faq"], PageLocation::Subpage),
        });
    }
    graph
}

pub fn graph(page: &Page) -> String {
    let items: Value = page
        .trail
        .iter()
        .enumerate()
        .map(|(index, node)| {
            json!({
                "@type":"ListItem","position":index+1,"name":node["title"],"item":node["url"]
            })
        })
        .collect();
    let mut graph = vec![json!({"@type":"BreadcrumbList","itemListElement":items})];
    graph.extend_from_slice(&page.entities);
    serialize(graph)
}

fn serialize(graph: Vec<Value>) -> String {
    json!({"@context":"https://schema.org","@graph":graph})
        .to_string()
        .replace("</", r"<\/")
}

pub fn home(site: &Value) -> String {
    let catalog = &site["catalog"];
    let info = &catalog["site"];
    let lessons = list(&catalog["lessons"]);
    let mut program = course(&site["courses"]["cherez-telo"], lessons, None);
    program["description"] = info["description"].clone();
    program["hasCourseInstance"]["courseWorkload"] = json!("PT14H");
    let mut graph = vec![
        json!({"@type":"WebSite","@id":reference("website")["@id"],"url":public_url("/"),
          "name":site["copy"]["meta"]["siteName"],"inLanguage":"ru"}),
        author(site, AuthorDetail::Full),
        program,
        json!({"@type":WebPageType::Web,"@id":reference("webpage")["@id"],"url":public_url("/"),
            "name":info["title"],"description":info["description"],"inLanguage":"ru","isPartOf":reference("website"),
            "about":reference("course"),"primaryImageOfPage":{"@type":"ImageObject","url":public_url(HERO),"width":1440,"height":960}}),
        item_list(
            lessons,
            PageLocation::Home,
            text(&site["copy"]["meta"]["lessonsTitle"]),
        ),
        faq(&site["faqItems"], PageLocation::Home),
    ];
    graph.extend(reviews(site, &site["reviews"]));
    serialize(graph)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_home_entities_claim_global_faq_and_lesson_ids() {
        let questions = json!([{"question": "Q", "answer": "A"}]);
        let home_faq = faq(&questions, PageLocation::Home);
        let local_faq = faq(&questions, PageLocation::Subpage);
        assert_eq!(home_faq["@id"], public_url("/#faq"));
        assert!(local_faq.get("@id").is_none());
        assert_eq!(home_faq["mainEntity"], local_faq["mainEntity"]);

        let lessons = item_list(&[], PageLocation::Home, "Lessons");
        let collection = item_list(&[], PageLocation::Subpage, "");
        assert_eq!(lessons["@id"], public_url("/#lessons-list"));
        assert!(lessons["name"].is_string());
        assert!(collection.get("@id").is_none());
        assert!(collection.get("name").is_none());
    }

    #[test]
    fn only_the_full_author_has_a_bio_and_publications() {
        let site = json!({
            "catalog": {"author": {"bio": ["First.", "Second."]}},
            "authorProfile": {"authorPhoto": "/photo.jpg"},
            "publications": [{"url": "/start/"}]
        });
        let summary = author(&site, AuthorDetail::Summary);
        let full = author(&site, AuthorDetail::Full);
        assert_eq!(summary["@id"], full["@id"]);
        assert_eq!(full["description"], "First. Second.");
        assert_eq!(full["image"], public_url("/photo.jpg"));
        assert_eq!(full["publishingPrinciples"], public_url("/about/"));
        assert_eq!(full["subjectOf"][0]["url"], public_url("/start/"));
        for field in ["description", "publishingPrinciples", "subjectOf"] {
            assert!(summary.get(field).is_none());
        }
    }

    #[test]
    fn page_types_serialize_to_schema_org_names() {
        assert_eq!(json!(WebPageType::Web), "WebPage");
        assert_eq!(json!(WebPageType::Collection), "CollectionPage");
        assert_eq!(json!(WebPageType::Contact), "ContactPage");
    }
}
