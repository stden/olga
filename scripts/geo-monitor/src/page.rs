use std::{fs, path::Path, sync::LazyLock};

use scraper::{Html, Selector};
use serde::{Deserialize, Serialize};

use crate::evidence::Evidence;

#[derive(Debug, Deserialize, Serialize)]
#[serde(untagged)]
pub enum Page {
    Missing {
        error: String,
    },
    Headings {
        // Earlier reports occasionally lack a title. Preserve them on retry.
        #[serde(skip_serializing_if = "Option::is_none")]
        title: Option<Vec<String>>,
        h1: Vec<String>,
        h2: Vec<String>,
    },
}

pub fn inspect_page(root: &Path, page: &str) -> Page {
    static HEADINGS: LazyLock<Selector> = LazyLock::new(|| Selector::parse("title,h1,h2").unwrap());
    let path = root.join(page.trim_matches('/')).join("index.html");
    let Ok(html) = fs::read_to_string(path) else {
        return Page::Missing {
            error: "Локальный HTML страницы не найден или недоступен.".into(),
        };
    };

    let (mut title, mut h1, mut h2) = (Vec::new(), Vec::new(), Vec::new());
    let document = Html::parse_document(&html);
    for element in document.select(&HEADINGS) {
        let text = element
            .text()
            .collect::<String>()
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ");
        if text.is_empty() {
            continue;
        }
        match element.value().name() {
            "title" => title.push(text),
            "h1" => h1.push(text),
            tag => {
                assert_eq!(tag, "h2", "unexpected heading selector");
                h2.push(text);
            }
        }
    }
    Page::Headings {
        title: Some(title),
        h1,
        h2,
    }
}

pub fn page_checks(page: &Page, evidence: &Evidence) -> Vec<String> {
    let Page::Headings { title, h1, h2 } = page else {
        return vec!["Сверить канонический URL и наличие собранной страницы.".into()];
    };
    if !evidence.site_citations.is_empty() {
        return Vec::new();
    }
    let mut checks =
        vec!["Сопоставить введение страницы с вопросом и первым абзацем ответа модели.".into()];
    if title.as_ref().is_none_or(Vec::is_empty) {
        checks.push("Добавить понятный заголовок страницы в title.".into());
    }
    if h1.is_empty() {
        checks.push("Добавить основной заголовок страницы.".into());
    }
    if h2.is_empty() {
        checks.push("Проверить, нужны ли подзаголовки для шагов или примеров.".into());
    }
    if evidence.site_search_results.is_empty() {
        checks
            .push("Проверить доступность канонической страницы поиску и точность её темы.".into());
    } else {
        checks.push(
            "Сравнить найденный раздел сайта с источниками, процитированными в ответе.".into(),
        );
    }
    checks
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn inspects_missing_empty_and_nested_headings_and_suggests_checks() {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("index.html");
        let mut evidence = Evidence {
            answer: String::new(),
            domain_in_answer: false,
            citations: vec![],
            site_citations: vec![],
            site_search_results: vec![],
        };
        let missing = inspect_page(root.path(), "/missing/");
        assert!(matches!(missing, Page::Missing { .. }));
        assert_eq!(
            page_checks(&missing, &evidence),
            ["Сверить канонический URL и наличие собранной страницы."]
        );
        fs::write(&path, [0xff, 0xfe, 0xfa]).unwrap();
        assert!(matches!(
            inspect_page(root.path(), "/"),
            Page::Missing { .. }
        ));

        fs::write(
            &path,
            "<title>   </title><p>Вне заголовка</p><h1> \n </h1><h2><span> </span></h2>",
        )
        .unwrap();
        let empty = inspect_page(root.path(), "/");
        assert_eq!(
            serde_json::to_value(&empty).unwrap(),
            json!({"title":[],"h1":[],"h2":[]})
        );
        let checks = page_checks(&empty, &evidence);
        assert_eq!(checks.len(), 5);
        assert_eq!(
            checks[1..],
            [
                "Добавить понятный заголовок страницы в title.",
                "Добавить основной заголовок страницы.",
                "Проверить, нужны ли подзаголовки для шагов или примеров.",
                "Проверить доступность канонической страницы поиску и точность её темы."
            ]
        );

        fs::write(
            &path,
            "<title>T</title><h1>H1 <b>текст</b></h1><h2> H2\n &amp; пример</h2>",
        )
        .unwrap();
        let page = inspect_page(root.path(), "/");
        assert_eq!(
            serde_json::to_value(&page).unwrap(),
            json!({"title":["T"],"h1":["H1 текст"],"h2":["H2 & пример"]})
        );
        evidence
            .site_citations
            .push("http://osancara.com/start/".into());
        assert!(page_checks(&page, &evidence).is_empty());
    }
}
