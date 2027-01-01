use memchr::{memchr, memchr_iter, memchr2_iter, memchr3_iter};
use std::collections::HashMap;

use crate::model::{AnchorTag, ImgTag, LinkTag, MediaEmbedTag, MediaKind, MetaTag, ParsedHtml};

fn decode_entity(entity: &str) -> Option<char> {
    match entity {
        "amp" => Some('&'),
        "lt" => Some('<'),
        "gt" => Some('>'),
        "quot" => Some('"'),
        "apos" | "#39" => Some('\''),
        "nbsp" => Some(' '),
        "laquo" => Some('«'),
        "raquo" => Some('»'),
        "mdash" => Some('—'),
        "ndash" => Some('–'),
        "middot" => Some('·'),
        "hellip" => Some('…'),
        _ if entity.starts_with("#x") || entity.starts_with("#X") => {
            char::from_u32(u32::from_str_radix(&entity[2..], 16).ok()?)
        }
        _ => char::from_u32(entity.strip_prefix('#')?.parse().ok()?),
    }
}

pub fn decode_html_entities(mut input: &str) -> String {
    const MAX_ENTITY_BYTES: usize = 12;
    let mut out = String::with_capacity(input.len());
    while let Some(amp) = memchr(b'&', input.as_bytes()) {
        out.push_str(&input[..amp]);
        input = &input[amp + 1..];
        // Cap the byte search even when an ampersand has no closing semicolon.
        let window = &input.as_bytes()[..input.len().min(MAX_ENTITY_BYTES + 1)];
        if let Some(end) = memchr(b';', window)
            && let Some(ch) = decode_entity(&input[..end])
        {
            out.push(ch);
            input = &input[end + 1..];
        } else {
            out.push('&');
        }
    }
    out.push_str(input);
    out
}

pub fn strip_tags(input: &str) -> String {
    let mut plain = String::with_capacity(input.len());
    let mut in_tag = false;
    let mut start = 0;
    for end in memchr2_iter(b'<', b'>', input.as_bytes()) {
        if !in_tag {
            plain.push_str(&input[start..end]);
        }
        plain.push(' ');
        in_tag = input.as_bytes()[end] == b'<';
        start = end + 1;
    }
    if !in_tag {
        plain.push_str(&input[start..]);
    }
    let decoded = decode_html_entities(&plain);
    decoded.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn find_ascii_ci(haystack: &str, needle: &str, from: usize) -> Option<usize> {
    let hay = haystack.as_bytes().get(from..)?;
    let needle = needle.as_bytes();
    let &first = needle.first()?;
    // Only try starts where the whole needle fits. HTML tag searches start with '<'.
    let starts = &hay[..=hay.len().checked_sub(needle.len())?];
    let matches = |&i: &usize| hay[i..i + needle.len()].eq_ignore_ascii_case(needle);
    let offset = if first.is_ascii_alphabetic() {
        memchr2_iter(
            first.to_ascii_lowercase(),
            first.to_ascii_uppercase(),
            starts,
        )
        .find(matches)
    } else {
        memchr_iter(first, starts).find(matches)
    };
    offset.map(|i| from + i)
}

fn strip_tag_blocks(html: &str, tag_name: &str) -> (String, Vec<(String, String)>) {
    let open_pat = format!("<{tag_name}");
    let close_pat = format!("</{tag_name}>");
    let mut stripped = String::with_capacity(html.len());
    let mut extracted = Vec::new();
    let mut cursor = 0;

    while let Some(open_start) = find_ascii_ci(html, &open_pat, cursor) {
        let after_name = open_start + open_pat.len();
        let next_byte = html.as_bytes().get(after_name).copied();
        if !matches!(next_byte, Some(b'>' | b' ' | b'\t' | b'\r' | b'\n')) {
            stripped.push_str(&html[cursor..after_name]);
            cursor = after_name;
            continue;
        }
        stripped.push_str(&html[cursor..open_start]);
        let Some(gt_rel) = html[open_start..].find('>') else {
            cursor = open_start;
            break;
        };
        let attrs = &html[after_name..open_start + gt_rel];
        let inner_start = open_start + gt_rel + 1;
        if let Some(close_start) = find_ascii_ci(html, &close_pat, inner_start) {
            extracted.push((
                attrs.to_string(),
                html[inner_start..close_start].to_string(),
            ));
            cursor = close_start + close_pat.len();
        } else {
            cursor = inner_start;
        }
    }
    stripped.push_str(&html[cursor..]);
    (stripped, extracted)
}

fn parse_attrs(raw_attrs: &str) -> Vec<(String, Option<String>)> {
    let mut attrs = Vec::new();
    let bytes = raw_attrs.as_bytes();
    let len = bytes.len();
    let mut i = 0;

    while i < len {
        while i < len && (bytes[i].is_ascii_whitespace() || bytes[i] == b'/' || bytes[i] == b'>') {
            i += 1;
        }
        if i >= len {
            break;
        }
        let name_start = i;
        while i < len
            && !bytes[i].is_ascii_whitespace()
            && bytes[i] != b'='
            && bytes[i] != b'/'
            && bytes[i] != b'>'
        {
            i += 1;
        }
        let name = raw_attrs[name_start..i].to_ascii_lowercase();
        while i < len && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        if i < len && bytes[i] == b'=' {
            i += 1;
            while i < len && bytes[i].is_ascii_whitespace() {
                i += 1;
            }
            let val = if i < len && (bytes[i] == b'"' || bytes[i] == b'\'') {
                let quote = bytes[i];
                i += 1;
                let v_start = i;
                while i < len && bytes[i] != quote {
                    i += 1;
                }
                let s = decode_html_entities(&raw_attrs[v_start..i]);
                if i < len && bytes[i] == quote {
                    i += 1;
                }
                s
            } else {
                let v_start = i;
                while i < len && !bytes[i].is_ascii_whitespace() && bytes[i] != b'>' {
                    i += 1;
                }
                decode_html_entities(&raw_attrs[v_start..i])
            };
            attrs.push((name, Some(val)));
        } else {
            attrs.push((name, None));
        }
    }
    attrs
}

fn attr_val<'a>(attrs: &'a [(String, Option<String>)], key: &str) -> Option<&'a str> {
    attrs
        .iter()
        .find(|(k, _)| k == key)
        .and_then(|(_, v)| v.as_deref())
}

fn extract_tag_inner_texts(html: &str, tag_name: &str) -> Vec<String> {
    let (_, blocks) = strip_tag_blocks(html, tag_name);
    blocks
        .into_iter()
        .map(|(_, inner)| strip_tags(&inner))
        .filter(|s| !s.is_empty())
        .collect()
}

pub fn count_unicode_words(text: &str) -> usize {
    text.split(|c: char| !c.is_alphanumeric() && c != '-' && c != '—')
        .filter(|w| w.chars().any(char::is_alphanumeric))
        .count()
}

// '>' inside a quoted attribute must not hide a later id or reference.
fn end_of_tag(tag: &str) -> Option<usize> {
    let bytes = tag.as_bytes();
    let mut quote = None;
    for i in memchr3_iter(b'>', b'"', b'\'', bytes) {
        match quote {
            Some(open) if bytes[i] == open => quote = None,
            Some(_) => {}
            None if bytes[i] == b'>' => return Some(i),
            None => quote = Some(bytes[i]),
        }
    }
    None
}

pub fn parse_html(raw: &str) -> ParsedHtml {
    let mut parsed = ParsedHtml::default();

    let (without_style, _) = strip_tag_blocks(raw, "style");
    let (body_clean, scripts) = strip_tag_blocks(&without_style, "script");
    for (attrs_raw, inner) in scripts {
        let attrs = parse_attrs(&attrs_raw);
        if attr_val(&attrs, "type")
            .map(|t| t.eq_ignore_ascii_case("application/ld+json"))
            .unwrap_or(false)
        {
            parsed.json_ld_blocks.push(inner.trim().to_string());
        }
    }
    parsed.body_without_style_script = body_clean.clone();

    if let Some(t) = extract_tag_inner_texts(&body_clean, "title")
        .into_iter()
        .next()
    {
        parsed.title = t;
    }

    parsed.h1s = extract_tag_inner_texts(&body_clean, "h1");
    for tag in ["h1", "h2", "h3"] {
        for text in extract_tag_inner_texts(&body_clean, tag) {
            parsed.headings_lower.push(text.to_lowercase());
        }
    }

    // Extract <main>...</main> for content word count
    let (_, mains) = strip_tag_blocks(&body_clean, "main");
    if let Some((_, main_inner)) = mains.first() {
        parsed.has_ul_bullets = find_ascii_ci(main_inner, "<li", 0).is_some();
        parsed.main_text = strip_tags(main_inner);
        parsed.main_word_count = count_unicode_words(&parsed.main_text);
        parsed.main_lower = parsed.main_text.to_lowercase();
    }

    let (_, bodies) = strip_tag_blocks(&body_clean, "body");
    let full_visible = bodies
        .first()
        .map(|(_, b)| strip_tags(b))
        .unwrap_or_else(|| strip_tags(&body_clean));
    parsed.full_text_lower = full_visible.to_lowercase();

    // Scan tags in body_clean
    let mut ids: HashMap<String, usize> = HashMap::new();
    let mut pos = 0;
    while let Some(lt_rel) = body_clean[pos..].find('<') {
        let tag_start = pos + lt_rel;
        if let Some(comment) = body_clean[tag_start..].strip_prefix("<!--") {
            let Some(end) = comment.find("-->") else {
                break;
            };
            pos = tag_start + "<!--".len() + end + "-->".len();
            continue;
        }
        let Some(gt_rel) = end_of_tag(&body_clean[tag_start + 1..]) else {
            break;
        };
        let raw_tag = &body_clean[tag_start + 1..tag_start + 1 + gt_rel];
        pos = tag_start + 1 + gt_rel + 1;

        let trimmed = raw_tag.trim_start();
        if trimmed.is_empty() || trimmed.starts_with('/') || trimmed.starts_with('!') {
            continue;
        }
        let name_end = trimmed
            .find(|c: char| c.is_ascii_whitespace() || c == '/')
            .unwrap_or(trimmed.len());
        let tag_name = trimmed[..name_end].to_ascii_lowercase();
        let attrs = parse_attrs(&trimmed[name_end..]);

        if let Some(id_val) = attr_val(&attrs, "id")
            && !id_val.is_empty()
        {
            *ids.entry(id_val.to_string()).or_insert(0) += 1;
            let labelable = match tag_name.as_str() {
                "input" => {
                    !attr_val(&attrs, "type").is_some_and(|ty| ty.eq_ignore_ascii_case("hidden"))
                }
                "button" | "select" | "textarea" | "meter" | "output" | "progress" => true,
                // A custom element can opt into form association at runtime.
                other => other.contains('-'),
            };
            if labelable {
                parsed.labelable_ids.insert(id_val.to_owned());
            }
        }
        for (attr_name, value) in &attrs {
            if matches!(
                attr_name.as_str(),
                "aria-labelledby" | "aria-describedby" | "aria-controls"
            ) || (tag_name == "label" && attr_name == "for")
            {
                parsed
                    .id_references
                    .push((attr_name.clone(), value.clone().unwrap_or_default()));
            }
            if attr_name == "style" {
                parsed.has_inline_style_attr = true;
            }
            if attr_name.starts_with("on")
                && attr_name.len() > 2
                && attr_name[2..].chars().all(|c| c.is_ascii_alphabetic())
            {
                parsed.has_inline_event_attr = true;
            }
        }

        match tag_name.as_str() {
            "html" => {
                if let Some(lang) = attr_val(&attrs, "lang") {
                    parsed.html_lang = lang.to_string();
                }
            }
            "meta" => {
                parsed.metas.push(MetaTag {
                    name: attr_val(&attrs, "name").unwrap_or("").to_string(),
                    property: attr_val(&attrs, "property").unwrap_or("").to_string(),
                    content: attr_val(&attrs, "content").unwrap_or("").to_string(),
                });
            }
            "link" => {
                parsed.links.push(LinkTag {
                    rel: attr_val(&attrs, "rel").unwrap_or("").to_string(),
                    href: attr_val(&attrs, "href").unwrap_or("").to_string(),
                    imagesrcset: attr_val(&attrs, "imagesrcset").unwrap_or("").to_string(),
                });
            }
            "a" => {
                if let Some(href) = attr_val(&attrs, "href") {
                    parsed.anchors.push(AnchorTag {
                        href: href.to_string(),
                    });
                }
            }
            "img" => {
                parsed.imgs.push(ImgTag {
                    src: attr_val(&attrs, "src").unwrap_or("").to_string(),
                    srcset: attr_val(&attrs, "srcset").unwrap_or("").to_string(),
                    width: attr_val(&attrs, "width").unwrap_or("").to_string(),
                    height: attr_val(&attrs, "height").unwrap_or("").to_string(),
                    alt: attrs
                        .iter()
                        .find(|(k, _)| k == "alt")
                        .map(|(_, v)| v.clone().unwrap_or_default()),
                    loading: attr_val(&attrs, "loading").unwrap_or("").to_string(),
                    snippet: trimmed.chars().take(80).collect(),
                });
            }
            "source" => {
                if let Some(srcset) = attr_val(&attrs, "srcset") {
                    parsed.source_srcsets.push(srcset.to_string());
                }
            }
            _ => {
                if let Some(kind) = MediaKind::from_tag_name(&tag_name) {
                    parsed.media_embeds.push(MediaEmbedTag {
                        kind,
                        preload: attr_val(&attrs, "preload").unwrap_or("").to_string(),
                        loading: attr_val(&attrs, "loading").unwrap_or("").to_string(),
                        src: attr_val(&attrs, "src").unwrap_or("").to_string(),
                    });
                }
            }
        }
    }

    parsed.ids = ids;
    parsed
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_html_metadata_ids_links_and_media() {
        let html = r##"<!DOCTYPE html>
<html lang="ru">
<head>
  <title>Тест &laquo;Урок&raquo;</title>
  <meta name="description" content="Описание &#8212; проверка">
  <link rel="canonical" href="http://osancara.com/faq/">
  <script type="application/ld+json">{"@context":"https://schema.org"}</script>
  <style>body{color:#000}</style>
</head>
<body>
  <main>
    <h1 id="top">Заголовок <span>практики</span></h1>
    <p>Текст с поддержкой баланса нервной системы.</p>
    <a href="#top">Вверх</a>
    <img src="/assets/test.webp" width="100" height="80" alt="Фото">
    <audio preload="none" src="/media/test.mp3"></audio>
  </main>
</body>
</html>"##;
        let doc = parse_html(html);
        assert_eq!(doc.html_lang, "ru");
        assert_eq!(doc.title, "Тест «Урок»");
        assert_eq!(doc.meta_name("description"), Some("Описание — проверка"));
        assert_eq!(doc.link_href("canonical"), Some("http://osancara.com/faq/"));
        assert_eq!(doc.h1s, vec!["Заголовок практики"]);
        assert_eq!(doc.ids.get("top"), Some(&1));
        assert_eq!(doc.imgs.len(), 1);
        assert_eq!(doc.media_embeds.len(), 1);
        assert!(!doc.has_inline_style_attr);
        assert!(!doc.has_inline_event_attr);
        assert!(doc.main_word_count >= 7);
    }

    #[test]
    fn decodes_all_html_entities_and_fallbacks() {
        let raw = "&amp;&lt;&gt;&quot;&apos;&#39;&nbsp;&laquo;&raquo;&mdash;&ndash;&middot;&hellip;&#x2014;&#X41;&#66;&unknown;&#xZZ;&#xD800;&#abc;&#9999999;&verylongentityname;A&B";
        let decoded = decode_html_entities(raw);
        assert_eq!(
            decoded,
            "&<>\"'' «»—–·…—AB&unknown;&#xZZ;&#xD800;&#abc;&#9999999;&verylongentityname;A&B"
        );
    }

    #[test]
    fn case_insensitive_search_preserves_byte_offsets_and_ascii_only_folding() {
        let text = format!("🙂{}Яяx<MaIn><main>abcABC", "путь".repeat(32));
        for needle in ["<main", "<MAIN>", "Abc", "aBC", "Я", "я", "ЯЯ", "🙂", ">"] {
            for from in 0..=text.len() + 1 {
                let expected = text.as_bytes().get(from..).and_then(|tail| {
                    tail.windows(needle.len())
                        .position(|window| window.eq_ignore_ascii_case(needle.as_bytes()))
                        .map(|offset| offset + from)
                });
                assert_eq!(
                    find_ascii_ci(&text, needle, from),
                    expected,
                    "{needle} at {from}"
                );
            }
        }
        assert_eq!(find_ascii_ci(&text, "<", usize::MAX), None);
    }

    #[test]
    fn strips_malformed_tags_without_losing_visible_unicode_text() {
        let visible = "Чай🙂".repeat(4096);
        let hidden = "скрыто".repeat(4096);
        let html = format!("{visible}<<div>{visible}<x{hidden}> &lt;3 >> конец<нет закрытия");
        assert_eq!(strip_tags(&html), format!("{visible} {visible} <3 конец"));
        assert_eq!(strip_tags("  слово>другое<незакрытый"), "слово другое");
        assert_eq!(strip_tags(""), "");
    }

    #[test]
    fn entity_length_limit_is_in_bytes_and_does_not_hide_later_entities() {
        let text = "🙂листья".repeat(1024);
        let raw = format!(
            "{text}&amp; &#{:011}; &#{:012}; &bad&amp; &{text};&lt;",
            65, 65
        );
        assert_eq!(
            decode_html_entities(&raw),
            format!("{text}& A &#{:012}; &bad& &{text};<", 65)
        );
        let unterminated = "&".repeat(2048);
        assert_eq!(decode_html_entities(&unterminated), unterminated);
    }

    #[test]
    fn covers_low_level_html_helpers_and_edge_cases() {
        assert_eq!(find_ascii_ci("abc", "a", 5), None);
        assert_eq!(find_ascii_ci("abc", "", 0), None);
        assert_eq!(find_ascii_ci("ab", "abc", 0), None);
        assert_eq!(find_ascii_ci("Hello World", "WORLD", 0), Some(6));
        assert_eq!(find_ascii_ci("Hello", "xyz", 0), None);

        // Prefix collision, unclosed open tag, and missing close tag
        let (s1, e1) = strip_tag_blocks("<stylex>keep</stylex><style>css</style>", "style");
        assert_eq!(s1, "<stylex>keep</stylex>");
        assert_eq!(e1.len(), 1);

        let (s2, e2) = strip_tag_blocks("before<style id=\"cut\"", "style");
        assert_eq!(s2, "before<style id=\"cut\"");
        assert!(e2.is_empty());

        let (s3, e3) = strip_tag_blocks("before<style>unclosed", "style");
        assert_eq!(s3, "beforeunclosed");
        assert!(e3.is_empty());

        // Attribute edge cases: spaces around '=', single/unquoted/unclosed quotes, boolean, trailing '/', '>'
        let attrs = parse_attrs("  a = \"1\" b = '2' c=unquoted flag / ");
        assert_eq!(attr_val(&attrs, "a"), Some("1"));
        assert_eq!(attr_val(&attrs, "b"), Some("2"));
        assert_eq!(attr_val(&attrs, "c"), Some("unquoted"));
        assert_eq!(attr_val(&attrs, "flag"), None);
        assert!(attrs.iter().any(|(k, v)| k == "flag" && v.is_none()));

        let unclosed_quote = parse_attrs("alt=\"unclosed");
        assert_eq!(attr_val(&unclosed_quote, "alt"), Some("unclosed"));

        let empty_name = parse_attrs(">");
        assert!(empty_name.is_empty());

        assert_eq!(count_unicode_words("онлайн-курс — 3 шага ... ---"), 3);
    }

    #[test]
    fn parses_fragment_inline_attrs_and_all_media_tags() {
        let html = r#"<html>
<script src="/app.js"></script>
<script>var x = 1;</script>
<h2>Раздел</h2>
<h3>Подраздел</h3>
<div id="" style="color:red" on="noop" on_custom="1" onclick="go()">Текст без body и main</div>
<a>Без href</a>
<img src="/assets/a.jpg" alt />
<picture><source srcset="/assets/a.webp 1x"><source type="image/webp"></picture>
<video preload="auto" src="/media/v.mp4"></video>
<iframe loading="lazy" src="https://example.com/embed"></iframe>
<>
<main><ul><li>Пункт списка</li></ul></main>
<div id="unclosed"#;
        let doc = parse_html(html);
        assert_eq!(doc.html_lang, "");
        assert_eq!(doc.title, "");
        assert!(doc.json_ld_blocks.is_empty());
        assert!(doc.has_inline_style_attr);
        assert!(doc.has_inline_event_attr);
        assert!(doc.has_ul_bullets);
        assert_eq!(doc.headings_lower.len(), 2);
        assert!(doc.anchors.is_empty());
        assert_eq!(doc.imgs.len(), 1);
        assert_eq!(doc.imgs[0].alt.as_deref(), Some(""));
        assert_eq!(doc.source_srcsets, vec!["/assets/a.webp 1x"]);
        assert_eq!(doc.media_embeds.len(), 2);
        assert_eq!(doc.media_embeds[0].kind, MediaKind::Video);
        assert_eq!(doc.media_embeds[1].kind, MediaKind::Iframe);

        // Also cover html without <main> and with only style-less non-onclick inline check
        let mini = parse_html("<p on1=\"no\">Короткий фрагмент</p>");
        assert!(!mini.has_inline_style_attr);
        assert!(!mini.has_inline_event_attr);
        assert_eq!(mini.main_word_count, 0);
        assert!(mini.full_text_lower.contains("короткий"));
    }
}
