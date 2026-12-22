use anyhow::{Result, ensure};
use minijinja::{Environment, UndefinedBehavior, syntax::SyntaxConfig, value::Serde};
use serde_json::Value;

/// Render only the fixed template. All database text, including inline
/// emphasis and link labels, passes through MiniJinja's HTML escaping.
pub fn render(site: &Value) -> Result<String> {
    ensure!(
        site["catalog"]["contact"]["telegramUrl"]
            .as_str()
            .is_some_and(|url| url.starts_with("https://t.me/")),
        "Expected an https://t.me/ contact URL"
    );
    let mut env = Environment::new();
    env.set_syntax(
        SyntaxConfig::builder()
            .keep_trailing_newline(true)
            .trim_blocks(true)
            .lstrip_blocks(true)
            .build()
            .expect("default delimiters"),
    );
    env.set_undefined_behavior(UndefinedBehavior::Strict);
    let html = env.render_named_str(
        "home.html",
        include_str!("../templates/home.html"),
        minijinja::Value::from(Serde(site)),
    )?;
    // Keep literal slashes for the static site's URL and text checks.
    Ok(html.replace("&#x2f;", "/"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn database_text_is_escaped_in_attributes_paragraphs_and_inline_marks() {
        let mut site = crate::model::load_site("2028-02-29").unwrap();
        site["copy"]["home"]["heroAlt"] = json!(r#"A "quotation" & a <tag>"#);
        site["catalog"]["author"]["bio"] = json!(["<b>Biography</b>"]);
        site["faqItems"] = json!([{"question": "Q & A", "answer": "<script>text</script>"}]);
        let slug = site["catalog"]["lessons"][0]["slug"].as_str().unwrap();
        let key = format!("emphasis_{slug}");
        site["copy"]["home"][key] = json!("<mark>");
        site["catalog"]["lessons"][0]["details"] = json!(["Before <mark> after"]);
        let html = render(&site).unwrap();
        assert!(html.contains(r#"alt="A &quot;quotation&quot; &amp; a &lt;tag&gt;""#));
        assert!(html.contains("&lt;b&gt;Biography&lt;/b&gt;"));
        assert!(html.contains("<summary>Q &amp; A</summary>"));
        assert!(html.contains("<p>&lt;script&gt;text&lt;/script&gt;</p>"));
        assert!(html.contains("<li>Before <strong>&lt;mark&gt;</strong> after</li>"));
    }

    #[test]
    fn invalid_contact_stops_rendering() {
        let site = json!({"catalog": {"contact": {"telegramUrl": "file:///example"}}});
        assert!(render(&site).is_err());
        let incomplete = json!({"catalog": {"contact": {"telegramUrl": "https://t.me/a"}}});
        let error = render(&incomplete).unwrap_err().to_string();
        assert!(error.contains("home.html"), "{error}");
    }
}
