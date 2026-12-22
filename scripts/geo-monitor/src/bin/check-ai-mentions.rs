use std::fmt::Write;
use std::process::ExitCode;

use clap::Parser;
use jiff::ZonedDateTime;
use olga_geo_monitor::{ApiKey, Perplexity, ProviderError, SITE_DOMAIN, send};
use reqwest::blocking::RequestBuilder;
use serde_json::{Value, json};

type Query = (&'static str, &'static str);
const QUERIES: [Query; 5] = [
    (
        "как снять блок в солнечном сплетении",
        "/lessons/energeticheskie-tsentry/",
    ),
    (
        "практики для гармонизации нервной системы",
        "/lessons/nervnaya-sistema/",
    ),
    (
        "практики для работы с фасциями и слепыми зонами",
        "/lessons/fastsii-i-slepye-zony/",
    ),
    (
        "дыхание 4-7-8 и 4-4-4-4 для быстрого возврата в баланс",
        "/practices/bystryy-vozvrat-v-balans/",
    ),
    (
        "как вернуть контакт с телом и выйти из выгорания",
        "/lessons/kontakt-s-soboy/",
    ),
];

/// Send five billable Sonar queries using PERPLEXITY_API_KEY and print Markdown.
#[derive(Parser)]
struct Args;

fn sonar_request(client: &Perplexity, question: &str) -> RequestBuilder {
    client.post(
        "https://api.perplexity.ai/chat/completions",
        &json!({
            "model": "sonar",
            "messages": [{"role": "user", "content": question}],
        }),
        60,
    )
}

// This short report counts any occurrence, unlike the weekly citation analysis.
fn is_mentioned(response: &Value) -> Result<bool, ProviderError> {
    let text = response["choices"][0]["message"]["content"]
        .as_str()
        .ok_or(ProviderError::Unreadable)?;
    let citations = response["citations"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str);
    Ok(std::iter::once(text)
        .chain(citations)
        .any(|s| s.to_ascii_lowercase().contains(SITE_DOMAIN)))
}

fn render_report(results: &[(Query, bool)], date: &str) -> String {
    let count = results.iter().filter(|(_, found)| *found).count();
    let mut report = format!(
        "# Упоминания {SITE_DOMAIN} в ответах ИИ — {date}\n\nУпоминаний: {count} из {}\n\n| Запрос | Упомянут | Страница для доработки |\n|---|---|---|\n",
        results.len()
    );
    for ((query, path), found) in results {
        if *found {
            writeln!(report, "| {query} | да |  |").unwrap();
        } else {
            writeln!(report, "| {query} | нет | http://{SITE_DOMAIN}{path} |").unwrap();
        }
    }
    report
}

fn report(
    fetch: &mut dyn FnMut(&str) -> Result<Value, ProviderError>,
) -> Result<String, ProviderError> {
    let mut results = Vec::new();
    for query in QUERIES {
        results.push((query, is_mentioned(&fetch(query.0)?)?));
    }
    Ok(render_report(
        &results,
        &ZonedDateTime::now().date().to_string(),
    ))
}

fn main() -> ExitCode {
    Args::parse();
    run(ApiKey::from_env(), &mut send)
}

fn run(
    key: Option<ApiKey>,
    send: &mut dyn FnMut(RequestBuilder) -> Result<Value, ProviderError>,
) -> ExitCode {
    let Some(key) = key else {
        eprintln!("Задайте переменную окружения PERPLEXITY_API_KEY");
        return ExitCode::FAILURE;
    };
    match Perplexity::new(key)
        .and_then(|client| report(&mut |question| send(sonar_request(&client, question))))
    {
        Ok(markdown) => {
            print!("{markdown}");
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn answer(body: &str) -> Value {
        json!({"choices":[{"message":{"content":body}}]})
    }

    #[test]
    fn reports_success_only_for_a_complete_sonar_batch() {
        assert_eq!(run(None, &mut send), ExitCode::FAILURE);
        let mut calls = 0;
        let status = run(ApiKey::parse("test-key"), &mut |request| {
            calls += 1;
            let request = request.build().unwrap();
            assert_eq!(request.headers()["authorization"], "Bearer test-key");
            Ok(answer("Ответ"))
        });
        assert_eq!(status, ExitCode::SUCCESS);
        assert_eq!(calls, QUERIES.len());

        for result in [Err(ProviderError::Http(429)), Ok(json!({}))] {
            let mut calls = 0;
            let mut response = Some(result);
            let status = run(ApiKey::parse("test-key"), &mut |_| {
                calls += 1;
                response.take().unwrap()
            });
            assert_eq!(status, ExitCode::FAILURE);
            assert_eq!(calls, 1);
        }
    }

    #[test]
    fn sends_authenticated_sonar_requests() {
        let client = Perplexity::new(ApiKey::parse("test-api-key").unwrap()).unwrap();
        let request = sonar_request(&client, "первый вопрос").build().unwrap();
        assert_eq!(
            request.url().as_str(),
            "https://api.perplexity.ai/chat/completions"
        );
        assert_eq!(request.method(), "POST");
        assert_eq!(request.headers()["authorization"], "Bearer test-api-key");
        assert_eq!(request.headers()["content-type"], "application/json");
        assert_eq!(request.timeout(), Some(&Duration::from_secs(60)));
        let payload: Value =
            serde_json::from_slice(request.body().unwrap().as_bytes().unwrap()).unwrap();
        assert_eq!(
            payload,
            json!({"model":"sonar","messages":[{"role":"user","content":"первый вопрос"}]})
        );
    }

    #[test]
    fn counts_text_or_optional_citations() {
        assert!(is_mentioned(&answer("Подробнее на OSANCARA.COM/lessons/")).unwrap());
        let mut response = answer("Текст");
        assert!(!is_mentioned(&response).unwrap());
        response["citations"] = json!([]);
        assert!(!is_mentioned(&response).unwrap());
        response["citations"] = json!(["https://example.org/one", "https://example.net/two"]);
        assert!(!is_mentioned(&response).unwrap());
        response["citations"][1] = json!("https://Osancara.Com/practices/");
        assert!(is_mentioned(&response).unwrap());
        assert_eq!(is_mentioned(&json!({})), Err(ProviderError::Unreadable));
    }

    #[test]
    fn renders_markdown_table_and_empty_results() {
        let report = render_report(
            &[
                (("запрос с упоминанием", "/lessons/nervnaya-sistema/"), true),
                (
                    (
                        "запрос без упоминания",
                        "/practices/bystryy-vozvrat-v-balans/",
                    ),
                    false,
                ),
            ],
            "2026-12-10",
        );
        assert_eq!(
            report,
            "# Упоминания osancara.com в ответах ИИ — 2026-12-10

Упоминаний: 1 из 2

| Запрос | Упомянут | Страница для доработки |
|---|---|---|
| запрос с упоминанием | да |  |
| запрос без упоминания | нет | http://osancara.com/practices/bystryy-vozvrat-v-balans/ |
"
        );
        assert!(render_report(&[], "2026-12-10").contains("Упоминаний: 0 из 0"));
    }

    #[test]
    fn queries_all_five_topics_in_order() {
        let mut calls = Vec::new();
        let report = report(&mut |question| {
            calls.push(question.to_owned());
            let mut response = answer(if calls.len() == 1 {
                "osancara.com"
            } else {
                "Ответ"
            });
            if calls.len() == 2 {
                response["citations"] =
                    json!(["https://example.org", "http://osancara.com/lessons/"]);
            }
            Ok(response)
        })
        .unwrap();
        assert_eq!(calls, QUERIES.map(|query| query.0));
        assert!(report.contains("Упоминаний: 2 из 5"));
        assert!(report.contains("| как снять блок в солнечном сплетении | да |  |"));
        assert!(report.contains("| практики для гармонизации нервной системы | да |  |"));
        assert!(report.contains("| практики для работы с фасциями и слепыми зонами | нет | http://osancara.com/lessons/fastsii-i-slepye-zony/ |"));
        assert!(report.contains("| дыхание 4-7-8 и 4-4-4-4 для быстрого возврата в баланс | нет | http://osancara.com/practices/bystryy-vozvrat-v-balans/ |"));
        assert!(report.contains("| как вернуть контакт с телом и выйти из выгорания | нет | http://osancara.com/lessons/kontakt-s-soboy/ |"));
    }
}
