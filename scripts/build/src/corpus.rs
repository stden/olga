use crate::{MCP_URL, origin, truncate};
use anyhow::Result;
use minijinja::{Environment, syntax::SyntaxConfig, value::Serde};
use serde_json::Value;

pub fn corpus(site: &Value) -> Result<(String, String)> {
    let mut env = Environment::new();
    env.set_syntax(
        SyntaxConfig::builder()
            .keep_trailing_newline(true)
            .build()
            .expect("default delimiters"),
    );
    env.add_global("origin", origin());
    env.add_global("mcp_url", MCP_URL);
    env.add_filter("brief", truncate);
    let context = minijinja::Value::from(Serde(site));
    Ok((
        env.render_named_str(
            "llms.txt",
            include_str!("../templates/llms.txt.j2"),
            &context,
        )?,
        env.render_named_str(
            "llms-full.txt",
            include_str!("../templates/llms-full.txt.j2"),
            &context,
        )?,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn guides_enrich_links_without_changing_canonical_urls() {
        let source = crate::model::load_site("2028-02-29").unwrap();
        let mut site = json!({
            "disclaimer":source["disclaimer"],"copy":source["copy"],
            "catalog": {
                "site": {"description": "Catalog"},
                "contact": {"telegramUrl": "https://t.me/example"},
                "courses": [],
                "dailyPractices": [],
                "lessons": [{"title":"One & two", "slug":"one", "badge":"1", "summary":"Summary", "pageUrl":"/one/"}],
            },
            "guideMd": "# Guide", "allInitiations": [], "extraCourseLessons": [],
            "courseExtras": {}, "lessonGuides": {}, "authorProfile": {}, "faqItems": []
        });
        let (brief, full) = corpus(&site).unwrap();
        assert!(brief.contains("- [One & two (1)](/one/) — Summary"));
        assert!(full.contains("- 1: One & two — /one/"));
        assert!(!full.contains("Пошаговая практика"));

        site["lessonGuides"]["one"] = json!({
            "h1Title": "Lesson", "answerFirst": "Answer", "theoryParagraphs": ["Theory"],
            "howTo": {"name": "Steps", "steps": [{"name": "First", "text": "Action"}]},
            "benefits": ["Benefit"], "faq": [{"question": "Q", "answer": "A"}]
        });
        let (brief, full) = corpus(&site).unwrap();
        assert!(brief.contains("- [One & two (1)](/one/) — Answer"));
        assert!(full.contains("### Lesson\n- URL: /one/\n- Краткий ответ: Answer"));
        assert!(full.contains("Пошаговая практика «Steps» (PT10M):\n1. First: Action"));
        assert!(full.contains("- Benefit\nЧастые вопросы:\n- Q — A"));
        assert!(full.ends_with(&format!("{}\n", crate::text(&site["disclaimer"]))));

        // Only the full corpus lists the questions, and only the brief one shortens summaries.
        let mut broken = site.clone();
        broken["faqItems"] = json!(5);
        let error = corpus(&broken).unwrap_err().to_string();
        assert!(error.contains("llms-full.txt"), "{error}");
        site["lessonGuides"]["one"]["answerFirst"] = json!(5);
        let error = corpus(&site).unwrap_err().to_string();
        assert!(error.contains("llms.txt"), "{error}");
    }
}
