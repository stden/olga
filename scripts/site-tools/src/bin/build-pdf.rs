use anyhow::{Context, Result};
use serde_json::{Value, json};
use site_tools::{
    catalog::{call, load_catalog},
    root, run_filter,
};
use std::env;

/// Path in the site root.
const PDF: &str = "guides/5-ezhednevnyh-praktik.pdf";

fn escape(text: &str) -> String {
    let mut result = String::new();
    for ch in text.chars() {
        if r"\#$@<>*_[]".contains(ch) {
            result.push('\\');
        }
        result.push(ch);
    }
    result
}

fn field<'a>(item: &'a Value, key: &str) -> Result<&'a str> {
    item[key]
        .as_str()
        .with_context(|| format!("Missing catalog field {key}"))
}

fn label(guide: &Value, key: &str) -> Result<String> {
    Ok(escape(field(guide, key)?))
}

// A Typst link target is a quoted string, not a markup block.
fn link(item: &Value, key: &str) -> Result<String> {
    Ok(field(item, key)?.replace('\\', "\\\\").replace('"', "\\\""))
}

fn practice_block(item: &Value, guide: &Value) -> Result<String> {
    let slug = field(item, "slug")?;
    let step_lines = guide[format!("steps_{slug}")]
        .as_str()
        .unwrap_or(field(item, "description")?)
        .lines()
        .map(|step| format!("  + {}", escape(step)))
        .collect::<Vec<_>>()
        .join("\n");
    let number = escape(field(item, "number")?);
    let title = escape(field(item, "title")?);
    let url = link(item, "pageUrl")?;
    let fragment = if slug == "bystryy-vozvrat-v-balans" {
        "#breath-timer"
    } else {
        ""
    };
    Ok(format!(
        r##"#block(
  width: 100%,
  fill: rgb("#fffdf8"),
  stroke: 0.7pt + rgb("#ead6cc"),
  radius: 10pt,
  inset: 12pt,
  breakable: false,
)[
  #text(fill: rgb("#804f66"), weight: "bold", size: 9.5pt)[{practice} {number}]
  #v(2pt)
  #text(font: "Georgia", size: 13pt, weight: "bold", fill: rgb("#351f2c"))[{title}]
  #v(6pt)
  #text(weight: "bold", size: 9.5pt, fill: rgb("#351f2c"))[{how}]
  #set text(size: 9.5pt, fill: rgb("#351f2c"))
{step_lines}
  #v(4pt)
  #text(size: 8.5pt, fill: rgb("#804f66"))[#link("{url}{fragment}")[{link}]]
]
#v(8pt)"##,
        practice = label(guide, "practice")?,
        how = label(guide, "how")?,
        link = label(guide, "link")?,
    ))
}

fn typst_source(catalog: &Value, guide: &Value) -> Result<String> {
    let practices = catalog["dailyPractices"]
        .as_array()
        .context("Missing practices")?
        .iter()
        .map(|practice| practice_block(practice, guide))
        .collect::<Result<Vec<_>>>()?
        .join("\n\n");
    let mut links = Vec::new();
    for course in catalog["courses"].as_array().context("Missing courses")? {
        let title = escape(field(course, "title")?);
        let url = link(course, "url")?;
        links.push(format!(r#"- #link("{url}")[{title}]"#));
    }
    let courses = links.join("\n");
    let handle = escape(field(&catalog["contact"], "telegramHandle")?);
    let author = escape(field(&catalog["author"], "name")?);
    let origin = link(&catalog["site"], "url")?;
    let host = escape(
        origin
            .trim_start_matches("https://")
            .trim_start_matches("http://"),
    );
    let telegram = link(&catalog["contact"], "telegramUrl")?;
    Ok(format!(
        r##"#set page(
  paper: "a4",
  margin: (top: 18mm, bottom: 18mm, left: 16mm, right: 16mm),
  fill: rgb("#fff7f2"),
  footer: [
    #line(length: 100%, stroke: 0.5pt + rgb("#ead6cc"))
    #v(4pt)
    #text(size: 8pt, fill: rgb("#604b53"))[
      {host} · {footer}
    ]
  ]
)
#set text(font: "DejaVu Sans", size: 10pt, fill: rgb("#351f2c"), lang: "ru")
#set par(leading: 0.62em)

#block(
  width: 100%,
  fill: rgb("#faeee4"),
  stroke: 0.8pt + rgb("#ead6cc"),
  radius: 12pt,
  inset: 14pt,
)[
  #text(size: 8.5pt, weight: "bold", fill: rgb("#804f66"))[{kicker}]
  #v(4pt)
  #text(font: "Georgia", size: 19pt, weight: "bold", fill: rgb("#351f2c"))[{title}]
  #v(5pt)
  #text(size: 10pt, fill: rgb("#604b53"))[
    {author_label}: {author} · {program}
  ]
]

#v(10pt)
{intro}

#v(8pt)
{practices}

#block(
  width: 100%,
  fill: rgb("#f3e2eb"),
  stroke: 0.7pt + rgb("#a97872"),
  radius: 10pt,
  inset: 12pt,
  breakable: false,
)[
  #text(font: "Georgia", size: 12pt, weight: "bold", fill: rgb("#351f2c"))[{related}]
  #v(4pt)
{courses}
  #v(4pt)
  {open} #link("{origin}/practices/")[{all}] {or} #link("{origin}/start/")[{start}]. {contact} #link("{telegram}")[{handle}].
]
"##,
        footer = label(guide, "footer")?,
        kicker = label(guide, "kicker")?,
        title = label(guide, "title")?,
        author_label = label(guide, "author")?,
        program = label(guide, "program")?,
        intro = label(guide, "intro")?,
        related = label(guide, "related")?,
        open = label(guide, "open")?,
        all = label(guide, "all")?,
        or = label(guide, "or")?,
        start = label(guide, "start")?,
        contact = label(guide, "contact")?,
    ))
}

fn main() -> Result<()> {
    let catalog = load_catalog(root())?;
    let site = call(root(), "db", "loadSiteContentFromDb", json!([]))?;
    let source = typst_source(&catalog, &site["copy"]["guide"])?;
    let typst = env::var_os("TYPST_BIN").unwrap_or_else(|| "typst".into());
    run_filter(root(), typst, &["compile", "-", PDF], source.as_bytes())
        .context("Typst failed (set TYPST_BIN to the executable)")?;
    println!("Generated {PDF}");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    fn practice_labels() -> Value {
        json!({"practice": "Practice", "how": "Steps", "link": "Read"})
    }

    #[test]
    fn unknown_practices_use_escaped_description() {
        let block = practice_block(
            &json!({
                "slug":"extra", "title":"#Body", "number":"06", "description":"[example]",
                "pageUrl":"https://example.test/"
            }),
            &practice_labels(),
        )
        .unwrap();
        assert!(block.contains(r"\#Body"));
        assert!(block.contains(r"+ \[example\]"));
        assert!(!block.contains("#breath-timer"));
    }

    #[test]
    fn labels_steps_and_link_targets_use_their_own_typst_escaping() {
        let mut guide = practice_labels();
        guide["steps_example"] = json!("Step #1\nStep [2]");
        guide["how"] = json!("Test #steps");
        let block = practice_block(
            &json!({
                "slug":"example", "number":"01", "title":"Practice", "description":"Fallback",
                "pageUrl":r#"https://example.test/a"b\c"#
            }),
            &guide,
        )
        .unwrap();
        assert!(block.contains("  + Step \\#1\n  + Step \\[2\\]"));
        assert!(block.contains(r"[Test \#steps]"));
        assert!(block.contains(r#"#link("https://example.test/a\"b\\c")"#));
        assert!(!block.contains("Fallback"));
    }

    fn catalog() -> Value {
        json!({
            "dailyPractices":[{"slug":"extra","title":"A","number":"1","description":"Take a walk","pageUrl":"/a/"}],
            "courses":[{"title":"Course", "url":"/courses/"}],
            "contact":{"telegramHandle":"@link", "telegramUrl":"https://t.me/link"},
            "site":{"url":"https://example.test"},
            "author":{"name":"Author"}
        })
    }

    #[test]
    fn guide_requires_every_label_but_can_use_the_practice_description_for_steps() {
        let catalog = catalog();
        let keys = [
            "practice", "how", "link", "footer", "kicker", "title", "author", "program", "intro",
            "related", "open", "all", "or", "start", "contact",
        ];
        let mut guide = json!({});
        for key in keys {
            guide[key] = json!(key);
        }
        let source = typst_source(&catalog, &guide).unwrap();
        assert!(source.contains("  + Take a walk\n"));
        for key in keys {
            let mut incomplete = guide.clone();
            incomplete.as_object_mut().unwrap().remove(key);
            let error = typst_source(&catalog, &incomplete).unwrap_err();
            assert_eq!(error.to_string(), format!("Missing catalog field {key}"));
        }
    }

    #[test]
    fn missing_fields_identify_the_broken_input() {
        let catalog = catalog();
        for path in [
            "/dailyPractices/0/slug",
            "/dailyPractices/0/description",
            "/dailyPractices/0/number",
            "/dailyPractices/0/title",
            "/dailyPractices/0/pageUrl",
            "/courses/0/title",
            "/courses/0/url",
            "/contact/telegramHandle",
            "/contact/telegramUrl",
            "/author/name",
            "/site/url",
        ] {
            let mut invalid = catalog.clone();
            *invalid.pointer_mut(path).unwrap() = Value::Null;
            let name = path.rsplit('/').next().unwrap();
            let error = typst_source(&invalid, &practice_labels()).unwrap_err();
            assert_eq!(error.to_string(), format!("Missing catalog field {name}"));
        }
        assert_eq!(
            typst_source(&json!({}), &practice_labels())
                .unwrap_err()
                .to_string(),
            "Missing practices"
        );
        assert_eq!(
            typst_source(&json!({"dailyPractices":[]}), &practice_labels())
                .unwrap_err()
                .to_string(),
            "Missing courses"
        );
    }
}
