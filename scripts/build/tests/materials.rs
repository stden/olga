use anyhow::Result;
use olga_build::{
    model::{Layouts, PageKind},
    pages, render,
};
use serde_json::{Value, json};
use site_tools::re;
use std::collections::HashMap;

fn site() -> Result<Value> {
    let course = json!({
        "title": "Course", "slug": "course", "url": "https://example.com/course/",
        "telegramUrl": "https://t.me/course", "paymentNote": "Payment"
    });
    let source = olga_build::model::load_site("2028-02-29")?;
    Ok(json!({
        "pages": source["pages"],"copy":source["copy"],
        "authorProfile": {}, "disclaimer":source["disclaimer"], "reviews": [],
        "courses": {"course": course, "cherez-telo": course}, "lessonGuides": {},
        "catalog": {"site": {"heading": "Catalog"},
            "courses": [course], "contact": {"telegramUrl": "https://t.me/course"},
            "lessons": [{"title": "Lesson", "summary": "Lead", "slug": "sample",
                "courseSlug": "course", "relatedInitiations": []}],
            "dailyPractices": [{"title": "Practice", "description": "Lead", "slug": "sample"}],
            "initiations": {"spaceIntro": ""}
        },
        "allInitiations": [{"title": "Initiation", "meta": "Lead", "slug": "sample"}]
    }))
}

// Render a rearranged layout in memory. Leave the live catalog and pages untouched.
fn materials(site: &Value) -> Result<HashMap<&'static str, String>> {
    use PageKind::*;
    let layouts = Layouts::parse(json!({
        "version": 1,
        "lesson": ["author","access","faq","related","details","benefits","media","howTo","theory"],
        "initiation": ["author","access","faq","related","whenUseful","benefits","theory"],
        "practice": ["actions","author","faq","related","guide","theory","howTo","whenUseful","timer"]
    }))?;
    let mut pages = pages::generate(site, &layouts)?;
    pages.retain(|p| matches!(p.kind, Lesson | Initiation | Practice));
    let mut documents = HashMap::new();
    for (page, body) in pages.iter().zip(render::render(site, &pages)?.bodies) {
        let html = render::document(
            site,
            page,
            &body,
            "",
            "<script src=\"/media.js\"></script>",
            "<script src=\"/tools.js\"></script>",
        );
        assert_eq!(
            html.contains("src=\"/media.js\""),
            html.contains("data-lazy-media")
        );
        assert_eq!(
            html.contains("src=\"/tools.js\""),
            html.contains("data-breath-timer")
        );
        documents.insert(page.kind.section(), html);
    }
    assert_eq!(documents.len(), 3);
    Ok(documents)
}

fn ordered_once(html: &str, markers: &[impl AsRef<str>]) {
    let mut rest = html;
    for marker in markers {
        let marker = marker.as_ref();
        assert_eq!(html.matches(marker).count(), 1, "{marker}");
        rest = rest
            .split_once(marker)
            .unwrap_or_else(|| panic!("{marker} out of order"))
            .1;
    }
}

fn check_anchors(html: &str, expected: &[&str]) {
    let links: Vec<_> = re!(r##"href="#([^"]+)""##)
        .captures_iter(html)
        .map(|c| c[1].to_owned())
        .collect();
    assert_eq!(links, expected);
    let ids: Vec<_> = links
        .iter()
        .map(|target| format!(r#"id="{target}""#))
        .collect();
    ordered_once(html, &ids);
}

#[test]
fn materials_without_optional_content_omit_sections_and_links() -> Result<()> {
    let mut site = site()?;
    site["catalog"]["lessons"][0]["details"] = json!([" "]);
    site["lessonGuides"]["sample"] = json!({
        "theoryParagraphs": [" "], "benefits": [""], "media": {"src": " "},
        "howTo": {"steps":[{"name":"", "text":" "}]},
        "faq": [{"question":" ", "answer":""}]
    });
    site["howTo"]["sample"] = json!({"steps": []});
    site["practiceGuides"]["sample"] = json!({"whyItWorks": [], "faq": [], "whenUseful": []});
    for (kind, html) in materials(&site)? {
        let optional = re!(
            r#"<ol|<ul|details-body|faq-list|data-lazy-media|data-breath-timer|FAQPage|HowTo|id="(?:theory|benefits|faq)""#
        );
        if let Some(found) = optional.find(&html) {
            panic!("unexpected {} in {kind}", found.as_str());
        }
        if kind == "practices" {
            check_anchors(&html, &["top"]);
        } else {
            check_anchors(&html, &["top", "overview", "access", "related"]);
        }
    }
    Ok(())
}

#[test]
fn reordered_layouts_drive_sections_links_and_structured_data() -> Result<()> {
    let mut site = site()?;
    let timer = "bystryy-vozvrat-v-balans";
    let faq = json!([{"question": "Q & Q?", "answer": "Answer"}]);
    let how_to = json!({"name": "Instructions", "steps": [{"name": "First", "text": "Breathe"}]});
    site["catalog"]["lessons"][0]["details"] = json!(["Detail"]);
    site["lessonGuides"]["sample"] = json!({
        "faq": faq, "howTo": how_to, "theoryParagraphs": ["Theory"],
        "benefits": ["Benefit"], "media": {"kind": "audio", "src": "/sample.mp3"}
    });
    site["initiationGuides"]["sample"] =
        json!({"faq": faq, "whenUseful": ["When"], "benefits": ["Benefit"], "howItWorks": [" "]});
    site["catalog"]["initiations"]["spaceIntro"] = json!("Fallback");
    site["catalog"]["dailyPractices"][0]["slug"] = json!(timer);
    site["howTo"][timer] = how_to;
    site["practiceGuides"][timer] =
        json!({"faq": faq, "whyItWorks": ["Theory"], "whenUseful": ["When"]});

    let pages = materials(&site)?;
    let lesson = &pages["lessons"];
    let initiation = &pages["initiations"];
    let practice = &pages["practices"];
    check_anchors(practice, &["top"]);
    for html in [lesson, initiation, practice] {
        ordered_once(
            html,
            &[
                "FAQPage",
                "Q & Q?",
                "<aside",
                "<summary>Q &amp; Q?</summary>",
            ],
        );
    }
    for html in [lesson, initiation] {
        check_anchors(
            html,
            &[
                "top", "overview", "access", "faq", "related", "benefits", "theory",
            ],
        );
    }
    for html in [lesson, practice] {
        ordered_once(
            html,
            &[
                "FAQPage",
                r#""@type":"HowTo""#,
                r#""text":"Breathe""#,
                "faq-list",
                "<strong>First:</strong> Breathe",
            ],
        );
    }
    ordered_once(
        lesson,
        &["<li>Detail", "<li>Benefit", "<figure", "<ol", "<p>Theory"],
    );
    ordered_once(
        initiation,
        &["faq-list", "<li>When", "<li>Benefit", ">Fallback</p>"],
    );
    ordered_once(
        practice,
        &[
            "Программа курса</a>",
            "<aside",
            "faq-list",
            "Куда двигаться дальше",
            r#"id="guide""#,
            "<p>Theory",
            "<ol",
            "<li>When",
            "data-breath-timer",
        ],
    );
    Ok(())
}
