use std::io::{self, Write};
use std::path::Path;

use olga_geo_monitor::{ProviderError, SITE_DOMAIN, berlin_now};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use tempfile::NamedTempFile;

use crate::evidence::{Evidence, response_evidence};
use crate::page::{Page, inspect_page, page_checks};
use crate::{MODEL, SITE_ROOT, WRITE_ERROR, read_json};

#[derive(Debug, Deserialize, Serialize, PartialEq, Eq)]
pub struct Query {
    id: String,
    query: String,
    page: String,
}

#[derive(Debug, Deserialize, Serialize)]
struct Measurement {
    #[serde(flatten)]
    evidence: Evidence,
    page_structure: Page,
    checks: Vec<String>,
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(tag = "status", rename_all = "lowercase")]
enum Status {
    Checked(Box<Measurement>),
    Error { error: String },
    Skipped { error: String },
}

#[derive(Debug, Deserialize, Serialize)]
struct Row {
    #[serde(flatten)]
    entry: Query,
    #[serde(flatten)]
    status: Status,
}

#[derive(Serialize)]
struct Report<'a> {
    week: &'a str,
    mode: &'static str,
    model: &'static str,
    measured_at: String,
    results: Vec<Row>,
}

fn links(urls: &[String]) -> String {
    if urls.is_empty() {
        "нет".into()
    } else {
        urls.join(", ")
    }
}

impl Report<'_> {
    fn markdown(&self) -> String {
        let checked: Vec<_> = self
            .results
            .iter()
            .filter_map(|row| match &row.status {
                Status::Checked(data) => Some(&data.evidence),
                _ => None,
            })
            .collect();
        let cited = checked
            .iter()
            .filter(|e| !e.site_citations.is_empty())
            .count();
        let retrieved = checked
            .iter()
            .filter(|e| !e.site_search_results.is_empty())
            .count();
        let mentioned = checked.iter().filter(|e| e.domain_in_answer).count();
        let mut lines = vec![
            format!("# Упоминания {SITE_DOMAIN} · {}", self.week),
            String::new(),
            format!("Режим — {}. Модель — {}.", self.mode, self.model),
            format!("Проверено {} из {} запросов.", checked.len(), self.results.len()),
            format!("Ссылка как источник — {cited}. Сайт в результатах поиска — {retrieved}. Домен в тексте ответа — {mentioned}."),
            String::new(),
            "Замер относится к указанной модели Perplexity и этому набору запросов. Пункты проверки страницы помогают редактору сравнить материалы с ответом. Сам замер не устанавливает причину отсутствия ссылки.".into(),
            String::new(),
        ];
        for row in &self.results {
            lines.push(format!(
                "## {}\n\nСтраница — {}.",
                row.entry.query, row.entry.page
            ));
            match &row.status {
                Status::Error { error } | Status::Skipped { error } => lines.push(error.clone()),
                Status::Checked(data) => {
                    let evidence = &data.evidence;
                    lines.push(format!("Ссылки на сайт в ответе — {}. Результаты поиска на сайте — {}. Домен в тексте — {}.",
                        links(&evidence.site_citations),
                        links(&evidence.site_search_results),
                        if evidence.domain_in_answer {"да"} else {"нет"},
                    ));
                    if let Page::Headings { h1, h2, .. } = &data.page_structure {
                        for (label, headings) in [("H1", h1), ("H2", h2)] {
                            if !headings.is_empty() {
                                lines.push(format!("{label} — {}.", headings.join(" · ")));
                            }
                        }
                    }
                    lines.extend(data.checks.iter().map(|check| format!("- {check}")));
                }
            }
            lines.push(String::new());
        }
        lines.join("\n")
    }

    fn write_json(&self, writer: &mut dyn Write) -> io::Result<()> {
        serde_json::to_writer_pretty(&mut *writer, self)?;
        writeln!(writer)
    }

    fn save(&self, path: &Path) -> io::Result<()> {
        atomic_write(path, &|out| self.write_json(out))?;
        atomic_write(&path.with_extension("md"), &|out| {
            out.write_all(self.markdown().as_bytes())
        })
    }
}

fn atomic_write(path: &Path, write: &dyn Fn(&mut dyn Write) -> io::Result<()>) -> io::Result<()> {
    let mut temporary = NamedTempFile::new_in(path.parent().unwrap())?;
    {
        let mut writer = io::BufWriter::new(temporary.as_file_mut());
        write(&mut writer).and_then(|_| writer.flush())?;
    }
    temporary.persist(path)?;
    Ok(())
}

fn measured_rows(path: &Path, entries: &[Query]) -> Result<Vec<Row>, String> {
    if !path.exists() {
        return Ok(vec![]);
    }

    #[derive(Deserialize)]
    struct Previous {
        model: String,
        results: Vec<Row>,
    }
    let previous: Previous = read_json(path)?;
    if previous.model != MODEL {
        return Err("Модель отличается от уже записанного замера за эту неделю.".into());
    }
    let mut rows = previous.results;
    rows.retain(|row| matches!(row.status, Status::Checked(_)) && entries.contains(&row.entry));
    rows.sort_by_key(|row| entries.iter().position(|entry| entry == &row.entry));
    Ok(rows)
}

fn measure(entry: &Query, response: &Value) -> Result<Measurement, ProviderError> {
    let evidence = response_evidence(response)?;
    let page_structure = inspect_page(Path::new(SITE_ROOT), &entry.page);
    let checks = page_checks(&page_structure, &evidence);
    Ok(Measurement {
        evidence,
        page_structure,
        checks,
    })
}

pub enum Mode {
    Fixture,
    Live,
}

pub fn run(
    path: &Path,
    week: &str,
    mut entries: Vec<Query>,
    mode: Mode,
    fetch: &mut dyn FnMut(&str) -> Result<Value, ProviderError>,
) -> Result<bool, String> {
    let (mode, model, results) = match mode {
        Mode::Fixture => {
            entries.truncate(1);
            ("проверка на примере", "offline-fixture", vec![])
        }
        Mode::Live => ("замер", MODEL, measured_rows(path, &entries)?),
    };
    let mut report = Report {
        week,
        mode,
        model,
        measured_at: berlin_now()
            .strftime("%Y-%m-%dT%H:%M:%S%.6f%:z")
            .to_string(),
        results,
    };
    let mut paused = false;
    if report.results.len() == entries.len() {
        report.save(path).map_err(|_| WRITE_ERROR)?;
    }
    for (index, entry) in entries.into_iter().enumerate() {
        // Keep later cached successes in every checkpoint, even if a retry is interrupted.
        if report
            .results
            .get(index)
            .is_some_and(|row| row.entry == entry)
        {
            continue;
        }
        let status = if paused {
            Status::Skipped {
                error: "Замер приостановлен из-за ответа API.".into(),
            }
        } else {
            match fetch(&entry.query).and_then(|response| measure(&entry, &response)) {
                Ok(data) => Status::Checked(Box::new(data)),
                Err(error) => {
                    paused = error.pauses_batch();
                    Status::Error {
                        error: error.to_string(),
                    }
                }
            }
        };
        report.results.insert(index, Row { entry, status });
        report.save(path).map_err(|_| WRITE_ERROR)?;
    }
    Ok(report
        .results
        .iter()
        .all(|row| matches!(row.status, Status::Checked(_))))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::fs;

    const WEEK: &str = "2026-W50";

    fn queries() -> Vec<Query> {
        (1..=4)
            .map(|id| Query {
                id: format!("q{id}"),
                query: format!("Вопрос {id}"),
                page: "/start/".into(),
            })
            .collect()
    }

    fn cached(id: u8) -> Value {
        json!({
            "id":format!("q{id}"), "query":format!("Вопрос {id}"), "page":"/start/",
            "status":"checked", "answer":"Ответ osancara.com [1].",
            "domain_in_answer":true,
            "citations":["http://osancara.com/start/"],
            "site_citations":["http://osancara.com/start/"],
            "site_search_results":["http://osancara.com/start/"],
            "page_structure":{"h1":["С чего начать"], "h2":["Первый шаг"]},
            "checks":[]
        })
    }

    #[test]
    fn rejects_model_changes_and_retries_only_stale_or_failed_entries() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("perplexity-2026-W50.json");
        assert!(measured_rows(&path, &queries()).unwrap().is_empty());
        fs::write(&path, r#"{"model":"other-model","results":[]}"#).unwrap();
        assert!(
            measured_rows(&path, &queries())
                .unwrap_err()
                .contains("Модель отличается")
        );

        let mut stale = cached(2);
        stale["query"] = json!("Вопрос 2 старый");
        let previous = json!({"model":MODEL, "results":[
            cached(1),
            stale,
            {"id":"q3","query":"Вопрос 3","page":"/start/","status":"error","error":"Прошлая ошибка"}
        ]});
        fs::write(&path, previous.to_string()).unwrap();
        let mut calls = Vec::new();
        let success = run(&path, WEEK, queries(), Mode::Live, &mut |query| {
            calls.push(query.to_owned());
            if query == "Вопрос 2" {
                Err(ProviderError::Invalid("Некорректный ответ для q2."))
            } else {
                Err(ProviderError::Http(429))
            }
        })
        .unwrap();
        assert!(!success);
        assert_eq!(calls, ["Вопрос 2", "Вопрос 3"]);
        let report: Value = read_json(&path).unwrap();
        let rows = report["results"].as_array().unwrap();
        assert_eq!(rows[0], cached(1));
        assert_eq!(
            rows.iter()
                .map(|row| row["status"].as_str().unwrap())
                .collect::<Vec<_>>(),
            ["checked", "error", "error", "skipped"]
        );
        let markdown = fs::read_to_string(path.with_extension("md")).unwrap();
        for line in [
            "Домен в тексте — да.",
            "H1 — С чего начать.",
            "H2 — Первый шаг.",
            "Замер приостановлен из-за ответа API.",
        ] {
            assert!(markdown.contains(line), "{line}");
        }

        let example: Value =
            serde_json::from_str(include_str!("../example-response.json")).unwrap();
        let mut calls = 0;
        for _ in 0..2 {
            assert!(
                run(&path, WEEK, queries(), Mode::Live, &mut |_| {
                    calls += 1;
                    Ok(example.clone())
                })
                .unwrap()
            );
            assert_eq!(calls, 3, "cached successes must never be requested again");
        }
    }

    #[test]
    fn interrupted_write_does_not_replace_the_previous_report() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("report.json");
        fs::write(&path, "previous").unwrap();
        let result = atomic_write(&path, &|writer| {
            writer.write_all(b"partial").unwrap();
            Err(io::Error::other("write interrupted"))
        });
        assert!(result.is_err());
        assert_eq!(fs::read_dir(directory.path()).unwrap().count(), 1);
        assert_eq!(fs::read_to_string(path).unwrap(), "previous");
    }

    #[test]
    fn exports_cached_results_in_order_without_empty_headings() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("report.json");
        let mut missing = cached(1);
        missing["page_structure"] = json!({"error":"Нет страницы"});
        let mut empty = cached(2);
        empty["page_structure"] = json!({"h1":[],"h2":[]});
        let cached = json!({"model":MODEL, "results":[empty,missing]});
        fs::write(&path, cached.to_string()).unwrap();
        let mut entries = queries();
        entries.truncate(2);
        let rows = measured_rows(&path, &entries).unwrap();
        let report = Report {
            week: WEEK,
            mode: "замер",
            model: MODEL,
            measured_at: String::new(),
            results: rows,
        };
        let markdown = report.markdown();
        assert!(markdown.contains("Проверено 2 из 2 запросов."));
        assert!(markdown.find("Вопрос 1").unwrap() < markdown.find("Вопрос 2").unwrap());
        assert!(!markdown.contains("H1 —"));
        assert!(!markdown.contains("H2 —"));
        let mut short_buffer = &mut [0; 8][..];
        assert!(report.write_json(&mut short_buffer).is_err());
    }

    #[test]
    fn corrupt_cache_and_failed_writes_stop_the_batch() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("report.json");
        fs::write(&path, "{").unwrap();
        let mut calls = 0;
        let mut fetch = |_: &str| {
            calls += 1;
            Ok(json!({}))
        };
        let error = run(&path, WEEK, queries(), Mode::Live, &mut fetch).unwrap_err();
        assert!(error.contains("Не удалось прочитать JSON"));
        assert_eq!(fs::read_to_string(&path).unwrap(), "{");

        let missing = directory.path().join("missing/report.json");
        let error = run(&missing, WEEK, queries(), Mode::Live, &mut fetch).unwrap_err();
        assert_eq!(error, WRITE_ERROR);
        let error = run(&missing, WEEK, vec![], Mode::Live, &mut fetch).unwrap_err();
        assert_eq!(error, WRITE_ERROR);
        assert_eq!(calls, 1);
    }

    #[test]
    fn each_checkpoint_preserves_later_cached_rows() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("perplexity-2026-W50.json");
        let previous = json!({"model": MODEL, "results":[cached(4)]});
        fs::write(&path, previous.to_string()).unwrap();
        let mut calls = 0;
        run(&path, WEEK, queries(), Mode::Live, &mut |_| {
            calls += 1;
            if calls == 1 {
                return Ok(serde_json::from_str(include_str!("../example-response.json")).unwrap());
            }
            // This is the on-disk state that would survive an interruption on call two.
            let partial: Value = read_json(&path).unwrap();
            assert_eq!(partial["results"][0]["id"], "q1");
            assert_eq!(partial["results"][1], cached(4));
            Err(ProviderError::Http(503))
        })
        .unwrap();
        assert_eq!(calls, 2);
    }
}
