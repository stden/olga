use crate::{
    HERO, host,
    model::{Block, Page, PageKind},
    public_url, schema,
};
use anyhow::{Context, Result, ensure};
use memchr::{memchr_iter, memmem};
use serde::Deserialize;
use serde_json::{Value, json};
use site_tools::{re, root, run_filter};
use std::borrow::Cow;

// Compile each component once in Node's module cache. No client bundle or hydration.
const SVELTE: &str = r#"
import { registerHooks } from 'node:module';
import { readFileSync } from 'node:fs';
import { compile } from 'svelte/compiler';
import { render } from 'svelte/server';

registerHooks({
  load(url, context, next) {
    if (!url.endsWith('.svelte')) return next(url, context);
    const filename = new URL(url);
    const source = readFileSync(filename, 'utf8').trim().replace(/(<\/script>|\{\/snippet\})\n/g, '$1');
    const { js } = compile(source, {
      filename: filename.pathname, generate: 'server', preserveWhitespace: true
    });
    return { format: 'module', source: js.code, shortCircuit: true };
  }
});
const [Page, Guide, Lead, Reviews] = await Promise.all(['Page', 'GuideOffer', 'Lead', 'Reviews']
  .map(async name => (await import('./scripts/build/components/' + name + '.svelte')).default));
const { site, pages } = JSON.parse(readFileSync(0, 'utf8'));
const html = (component, props) => render(component, { props: { site, ...props } }).body;
process.stdout.write(JSON.stringify({
  bodies: pages.map(page => html(Page, { page })),
  guide: html(Guide, { home: true }),
  lead: html(Lead),
  reviews: html(Reviews, { items: site.reviews, showCourse: true })
}));
"#;

#[derive(Deserialize)]
pub struct Fragments {
    pub bodies: Vec<String>,
    pub guide: String,
    pub lead: String,
    pub reviews: String,
}

// Remove hydration boundaries and keep the site's existing SVG and attribute style.
fn static_html(fragment: &str) -> String {
    let markup = re!(r"<!--(?:\[(?:!|-?\d+)?|\])?-->")
        .replace_all(fragment, "")
        .replace("></path>", "/>")
        .replace("></circle>", "/>");
    // Skip tag matching and another copy on pages without empty attributes.
    if memmem::find(markup.as_bytes(), b"=\"\"").is_none() {
        return markup;
    }
    re!(r#"<(?:section|a|details)\s[^>]*>"#)
        .replace_all(&markup, |tag: &regex::Captures| {
            re!(r#" (data-[a-z-]+|open)="""#)
                .replace_all(&tag[0], " $1")
                .into_owned()
        })
        .into_owned()
}

/// Remove spaces and tabs on otherwise empty lines, preserving every newline.
pub fn strip_blank_indentation(html: &str) -> Cow<'_, str> {
    let bytes = html.as_bytes();
    let mut output = None;
    let mut start = 0;
    let mut copied = 0;
    for end in memchr_iter(b'\n', bytes).chain([bytes.len()]) {
        let line = &bytes[start..end];
        // Most indented HTML lines end in '>', so check the last byte first.
        if !line.is_empty() && line.iter().rev().all(|b| matches!(b, b' ' | b'\t')) {
            output
                .get_or_insert_with(|| String::with_capacity(html.len()))
                .push_str(&html[copied..start]);
            copied = end;
        }
        start = end + 1;
    }
    if let Some(mut output) = output {
        output.push_str(&html[copied..]);
        Cow::Owned(output)
    } else {
        Cow::Borrowed(html)
    }
}

pub fn render(site: &Value, pages: &[Page]) -> Result<Fragments> {
    let input = json!({"site":site, "pages":pages}).to_string();
    let out = run_filter(
        root(),
        "node",
        &["--input-type=module", "-e", SVELTE],
        input.as_bytes(),
    )
    .context("rendering Svelte components")?;
    parse_fragments(&out, pages.len())
}

fn parse_fragments(out: &[u8], expected: usize) -> Result<Fragments> {
    let mut fragments: Fragments = serde_json::from_slice(out)?;
    ensure!(
        fragments.bodies.len() == expected,
        "invalid Svelte response"
    );
    for fragment in fragments.bodies.iter_mut().chain([
        &mut fragments.guide,
        &mut fragments.lead,
        &mut fragments.reviews,
    ]) {
        *fragment = static_html(fragment);
    }
    Ok(fragments)
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

pub fn document(
    site: &Value,
    page: &Page,
    body: &str,
    clarity: &str,
    app: &str,
    tools: &str,
) -> String {
    use PageKind::*;
    let extra = match page.kind {
        Start | Practices | Quiz => tools,
        Practice if page.blocks.contains(Block::Timer) => tools,
        Lesson if page.blocks.contains(Block::Media) => app,
        _ => "",
    };
    let og_type = match page.kind {
        Lesson | Practice | Initiation | Article => "article",
        About => "profile",
        _ => "website",
    };
    let attr = |field: &Value| escape(crate::text(field)).replace('"', "&quot;");
    let title_text = escape(&page.title);
    let head = format!(
        include_str!("../templates/head.html"),
        title_text = title_text,
        title = title_text.replace('"', "&quot;"),
        description = escape(&page.description).replace('"', "&quot;"),
        url = page.path.url(),
        og_type = og_type,
        byline = match page.kind {
            Article | Articles => host().to_owned(),
            _ => attr(&site["copy"]["author"]["name"]),
        },
        site_name = attr(&site["copy"]["meta"]["siteName"]),
        image_alt = attr(&site["copy"]["meta"]["imageAlt"]),
        hero = public_url(HERO),
        schema = schema::graph(page),
        scripts = format_args!("{extra}{clarity}")
    );
    format!("{head}{body}\n</html>\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_svelte_ssr_components_execute_every_v8_range() {
        let site = crate::model::load_site("2028-02-29").unwrap();
        let layouts = crate::model::Layouts::parse(crate::data("page-layouts").unwrap()).unwrap();
        let pages = crate::pages::generate(&site, &layouts).unwrap();
        // Run the production compiler hook and render the whole catalog before
        // exercising additional component states in the same V8 session.
        let script = format!(
            r#"
            import {{ startCoverage, checkComponents }} from './tests/svelte-coverage.mjs';
            const session = await startCoverage();
            {SVELTE}
            await checkComponents(session, html, site, pages);
        "#
        );
        let input = serde_json::to_vec(&json!({ "site": site, "pages": pages })).unwrap();
        run_filter(
            root(),
            "node",
            &["--input-type=module", "-e", &script],
            &input,
        )
        .unwrap();
    }

    #[test]
    fn malformed_or_incomplete_ssr_responses_cannot_pair_bodies_with_the_wrong_pages() {
        assert!(parse_fragments(b"{}", 0).is_err());
        let reply = br#"{"bodies":["one"],"lead":"","guide":"","reviews":""}"#;
        assert_eq!(parse_fragments(reply, 1).unwrap().bodies, ["one"]);
        for expected in [0, 2] {
            let err = parse_fragments(reply, expected).err().unwrap();
            assert_eq!(err.to_string(), "invalid Svelte response");
        }
    }

    #[test]
    fn blank_lines_keep_newlines_and_all_other_bytes() {
        let text = "  \t\n\n  текст  \n\t \r\n\t\n\u{a0}\n🙂\n ";
        assert_eq!(
            strip_blank_indentation(text),
            "\n\n  текст  \n\t \r\n\n\u{a0}\n🙂\n"
        );
        for width in [0, 1, 15, 16, 17, 31, 32, 33, 63, 64, 65, 4096] {
            let pad = " ".repeat(width);
            let html = format!("{pad}Ж\n{pad}\n\t\n🙂{pad}\n{pad}");
            assert_eq!(
                strip_blank_indentation(&html),
                re!(r"(?m)^[\t ]+$").replace_all(&html, "")
            );
        }
        for html in ["", "\n\n", "\t html \n\r\n", "日本語\nтекст"] {
            assert!(matches!(
                strip_blank_indentation(html),
                std::borrow::Cow::Borrowed(_)
            ));
        }
    }

    #[test]
    fn empty_attributes_only_change_inside_supported_tags() {
        let text = "Я🙂".repeat(4096);
        let html = format!(
            r#"<section id="a">{text} open=""<a data-ok=""><details open=""><p open=""></p>"#
        );
        assert_eq!(
            static_html(&html),
            format!(r#"<section id="a">{text} open=""<a data-ok><details open><p open=""></p>"#)
        );
        let plain = format!(r#"<section id="x">{text}<a href="/"></a></section>"#);
        assert_eq!(static_html(&plain), plain);
    }

    #[test]
    fn static_output_preserves_text_and_non_svelte_comments() {
        let body = r#"<!--[--><!--[-1--><details open=""><!---->use open=""<!--]--></details><!--[12--><!--note--><!--]-->"#;
        assert_eq!(
            static_html(body),
            r#"<details open>use open=""</details><!--note-->"#
        );
    }

    #[test]
    fn document_escapes_text_attributes_and_json_independently() {
        let title = r#"<b> & "quotes" </script>"#;
        let page = Page::new(
            PageKind::Contact,
            &json!({"title":title}),
            title,
            title,
            vec![],
        )
        .unwrap();
        let html = document(
            &json!({"copy":{"author":{"name":title}}}),
            &page,
            "<body></body>",
            "",
            "",
            "",
        );
        assert!(html.contains(r#"<title>&lt;b&gt; &amp; "quotes" &lt;/script&gt;</title>"#));
        assert!(html.contains(r#"content="&lt;b&gt; &amp; &quot;quotes&quot; &lt;/script&gt;""#));
        assert_eq!(html.matches("</script>").count(), 1);
        let graph: Value = serde_json::from_str(&schema::graph(&page)).unwrap();
        assert_eq!(graph["@graph"][0]["itemListElement"][1]["name"], title);
    }
}
