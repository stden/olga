use std::collections::{HashMap, HashSet};
use std::sync::LazyLock;

use olga_geo_monitor::{ProviderError, SITE_DOMAIN};
use regex::Regex;
use reqwest::Url;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use ProviderError::Invalid;

static URL: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"(?i)https?://[^\s<>\])"']+"#).unwrap());
static DOMAIN: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(&format!(
        r"(?i)(^|[^\w.@-]){}($|[^\w@.-]|\.(?:$|[^\w.-]))",
        regex::escape(SITE_DOMAIN)
    ))
    .unwrap()
});
static REFERENCE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\[([0-9]+)\]").unwrap());

fn site_url(url: &str) -> bool {
    Url::parse(url).is_ok_and(|url| {
        matches!(url.scheme(), "http" | "https")
            && url.host_str() == Some(SITE_DOMAIN)
            && url.username().is_empty()
            && url.password().is_none()
    })
}

fn mentions_site(answer: &str) -> bool {
    URL.find_iter(answer)
        .any(|m| site_url(m.as_str().trim_end_matches(['.', ',', ';', ':', '!', '?'])))
        || DOMAIN.is_match(&URL.replace_all(answer, " "))
}

#[derive(Debug, Deserialize, Serialize)]
pub struct Evidence {
    pub answer: String,
    pub domain_in_answer: bool,
    pub citations: Vec<String>,
    pub site_citations: Vec<String>,
    pub site_search_results: Vec<String>,
}

fn parts<'a>(item: &'a Value, key: &str) -> Result<&'a [Value], ProviderError> {
    match item.get(key) {
        None => Ok(&[]),
        Some(Value::Array(items)) if items.iter().all(Value::is_object) => Ok(items),
        _ => Err(Invalid("Perplexity вернула неожиданный формат данных.")),
    }
}

fn add_unique(urls: &mut Vec<String>, url: &str) {
    if !urls.iter().any(|entry| entry == url) {
        urls.push(url.to_owned());
    }
}

pub fn response_evidence(response: &Value) -> Result<Evidence, ProviderError> {
    if response["status"] != "completed" {
        return Err(Invalid("Perplexity не вернула завершённый ответ."));
    }
    let items = response["output"]
        .as_array()
        .filter(|items| items.iter().all(Value::is_object))
        .ok_or(Invalid("Perplexity вернула неожиданный формат ответа."))?;
    if !items.iter().any(|item| item["type"] == "search_results") {
        return Err(Invalid("В ответе нет данных веб-поиска."));
    }

    let mut answers = Vec::new();
    let mut by_id: HashMap<u64, HashSet<&str>> = HashMap::new();
    let mut site_search_results = Vec::new();
    for item in items {
        if item["type"] == "message" && item["role"] == "assistant" {
            for part in parts(item, "content")? {
                if part["type"] == "output_text"
                    && let Some(text) = part["text"].as_str()
                {
                    answers.push(text);
                }
            }
        } else if item["type"] == "search_results" {
            for result in parts(item, "results")? {
                let Some(url) = result["url"].as_str() else {
                    continue;
                };
                if site_url(url) {
                    add_unique(&mut site_search_results, url);
                }
                if let Some(id) = result["id"].as_u64() {
                    by_id.entry(id).or_default().insert(url);
                }
            }
        }
    }

    let answer = answers.join("\n").trim().to_owned();
    if answer.is_empty() {
        return Err(Invalid("В ответе нет текста модели."));
    }
    // A reference is evidence only when its number identifies exactly one URL.
    let mut citations = Vec::new();
    for reference in REFERENCE.captures_iter(&answer) {
        if let Ok(id) = reference[1].parse::<u64>()
            && let Some(urls) = by_id.get(&id)
            && urls.len() == 1
        {
            add_unique(&mut citations, urls.iter().next().unwrap());
        }
    }

    Ok(Evidence {
        domain_in_answer: mentions_site(&answer),
        answer,
        site_citations: citations
            .iter()
            .filter(|url| site_url(url))
            .cloned()
            .collect(),
        citations,
        site_search_results,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn example() -> Value {
        serde_json::from_str(include_str!("../example-response.json")).unwrap()
    }

    #[test]
    fn absent_result_and_content_lists_are_empty() {
        let response = json!({"status":"completed","output":[
            {"type":"search_results"},
            {"type":"message","role":"assistant"},
            {"type":"message","role":"assistant","content":[{"type":"output_text","text":"Ответ [1]"}]}
        ]});
        let evidence = response_evidence(&response).unwrap();
        assert_eq!(evidence.answer, "Ответ [1]");
        assert!(evidence.citations.is_empty());
        assert!(evidence.site_search_results.is_empty());
    }

    #[test]
    fn accepts_the_exact_domain_in_text_and_urls() {
        for text in [
            "Источник — osancara.com.",
            "http://osancara.com/start/, см. выше.",
            "OSANCARA.COM",
        ] {
            assert!(mentions_site(text));
        }
        for text in [
            "https://example.org/?where=osancara.com",
            "http://osancara.com@example.org",
            "osancara.com.example.org",
            "fake.osancara.com",
            "mail@osancara.com",
            "a-osancara.com",
        ] {
            assert!(!mentions_site(text), "{text}");
        }
        assert!(site_url("http://osancara.com/start/"));
        for url in [
            "ftp://osancara.com/start/",
            "https://user@osancara.com/start/",
            "https://[invalid",
        ] {
            assert!(!site_url(url));
        }
    }

    #[test]
    fn counts_only_unambiguous_numbered_citations_once_in_answer_order() {
        let mut response = example();
        response["output"][1]["content"][0]["text"] = json!("Домены [3], сайт [2][2].");
        let evidence = response_evidence(&response).unwrap();
        assert_eq!(evidence.site_citations.len(), 1);
        assert!(!evidence.domain_in_answer);

        response["output"][0]["results"] = json!([
            {"id":1,"url":null},
            {"id":"two","url":"http://osancara.com/start/"},
            {"id":4,"url":"http://osancara.com/a/"},
            {"id":4,"url":"https://example.org/b/"},
            {"id":5,"url":"http://osancara.com/practices/"},
            {"id":5,"url":"http://osancara.com/practices/"},
        ]);
        response["output"][1]["content"][0]["text"] =
            json!("Неоднозначная [4], несуществующая [99] и точная [5].");
        let evidence = response_evidence(&response).unwrap();
        assert_eq!(evidence.citations, ["http://osancara.com/practices/"]);
        assert_eq!(evidence.site_citations, evidence.citations);
        assert_eq!(
            evidence.site_search_results,
            [
                "http://osancara.com/start/",
                "http://osancara.com/a/",
                "http://osancara.com/practices/"
            ]
        );
    }

    #[test]
    fn rejects_incomplete_and_malformed_payloads() {
        for bad in [json!([]), json!({"status":"in_progress"})] {
            assert!(
                response_evidence(&bad)
                    .unwrap_err()
                    .to_string()
                    .contains("завершённый ответ")
            );
        }
        for (output, error) in [
            (json!(null), "неожиданный формат ответа"),
            (json!(["not-a-dict"]), "неожиданный формат ответа"),
            (
                json!([{"type":"message","role":"assistant","content":[{"type":"output_text","text":"Ответ"}]}]),
                "нет данных веб-поиска",
            ),
            (
                json!([
                    {"type":"search_results","results":[]},
                    {"type":"message","role":"user","content":[{"type":"output_text","text":"Вопрос"}]},
                    {"type":"message","role":"assistant","content":[{"type":"reasoning","text":"Черновик"},{"type":"output_text","text":"   "}]}
                ]),
                "нет текста модели",
            ),
            (
                json!([{"type":"search_results","results":[]},{"type":"message","role":"assistant","content":null}]),
                "неожиданный формат данных",
            ),
            (
                json!([{"type":"search_results","results":[null]},{"type":"message","role":"assistant","content":[{"type":"output_text","text":"Ответ"}]}]),
                "неожиданный формат данных",
            ),
        ] {
            let message = response_evidence(&json!({"status":"completed","output":output}))
                .unwrap_err()
                .to_string();
            assert!(message.contains(error), "{message}");
        }
    }
}
