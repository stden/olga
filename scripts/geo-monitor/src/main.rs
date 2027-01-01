mod evidence;
mod page;
mod report;

use std::fs::{self, DirBuilder, OpenOptions, TryLockError};
use std::io;
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use std::path::{Component, Path, PathBuf};
use std::process::ExitCode;

use clap::{ArgGroup, Parser};
use olga_geo_monitor::{ApiKey, Perplexity, ProviderError, berlin_now, iso_week, send};
use report::Mode;
use reqwest::blocking::RequestBuilder;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};

const QUERIES: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/queries.json");
const SITE_ROOT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");
const PUBLIC_ROOT: &str = "/srv/olga";
const MODEL: &str = "openai/gpt-6-luna";
const WRITE_ERROR: &str = "Не удалось записать отчёт в указанную директорию.";

/// Check first-party URLs in Perplexity Agent API responses.
#[derive(Parser)]
#[command(group(ArgGroup::new("mode").required(true).args(["live", "fixture"])))]
struct Args {
    /// Request billable Perplexity answers.
    #[arg(long)]
    live: bool,
    /// Read an example response without API access.
    #[arg(long)]
    fixture: Option<PathBuf>,
    /// Private report directory, outside the website.
    #[arg(long)]
    output_dir: Option<PathBuf>,
}

fn read_json<T: DeserializeOwned>(path: &Path) -> Result<T, String> {
    fs::read(path)
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .ok_or_else(|| {
            format!(
                "Не удалось прочитать JSON в файле {}.",
                path.file_name().unwrap_or_default().to_string_lossy()
            )
        })
}

fn agent_request(client: &Perplexity, query: &str) -> RequestBuilder {
    client.post("https://api.perplexity.ai/v1/agent", &json!({
        "model": MODEL,
        "input": query,
        "instructions": "Выполни поиск в интернете и дай краткий нейтральный ответ на русском. Для каждого источника, на который опирается ответ, укажи его номер из результатов поиска рядом с соответствующим утверждением, например [1][2].",
        "language_preference": "ru",
        "max_output_tokens": 550,
        "max_steps": 1,
        "store": false,
        "tool_choice": "required",
        "tools": [{"type": "web_search", "search_type": "fast", "max_results": 8}],
    }), 40)
}

fn default_directory() -> Option<PathBuf> {
    std::env::var_os("XDG_STATE_HOME")
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
        .or_else(|| std::env::home_dir().map(|home| home.join(".local/state")))
        .map(|state| state.join("olga-geo-monitor"))
}

// Resolve symlinked parents before creating any missing directories.
fn resolve_path(path: &Path) -> io::Result<PathBuf> {
    let mut resolved = PathBuf::new();
    for component in std::path::absolute(path)?.components() {
        if component == Component::ParentDir {
            resolved.pop();
        } else {
            resolved.push(component);
            if resolved.is_symlink() {
                resolved = resolved.canonicalize()?;
            }
        }
    }
    Ok(resolved)
}

fn lock_error(error: TryLockError) -> &'static str {
    match error {
        TryLockError::WouldBlock => "Замер за эту неделю уже выполняется.",
        TryLockError::Error(_) => WRITE_ERROR,
    }
}

fn private_directory(
    output: Option<PathBuf>,
    public_roots: &[&str],
) -> Result<PathBuf, &'static str> {
    let output = output.ok_or(WRITE_ERROR)?;
    let directory = resolve_path(&output).map_err(|_| WRITE_ERROR)?;
    for root in public_roots {
        if directory.starts_with(resolve_path(Path::new(root)).map_err(|_| WRITE_ERROR)?) {
            return Err("Сохраняйте отчёты за пределами каталога публичного сайта.");
        }
    }
    DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(&directory)
        .map_err(|_| WRITE_ERROR)?;
    Ok(directory)
}

fn run(
    args: Args,
    week: &str,
    queries: &Path,
    api_key: fn() -> Option<ApiKey>,
    send: &mut dyn FnMut(RequestBuilder) -> Result<Value, ProviderError>,
) -> Result<bool, String> {
    let directory = private_directory(
        args.output_dir.or_else(default_directory),
        &[SITE_ROOT, PUBLIC_ROOT],
    )?;
    let prefix = if args.fixture.is_some() {
        "fixture"
    } else {
        "perplexity"
    };
    let path = directory.join(format!("{prefix}-{week}.json"));
    let lock = OpenOptions::new()
        .create(true)
        .append(true)
        .mode(0o600)
        .open(path.with_extension("lock"))
        .map_err(|_| WRITE_ERROR)?;
    lock.try_lock().map_err(lock_error)?;

    let entries = read_json(queries)?;
    let success = if let Some(fixture) = args.fixture {
        let response: Value = read_json(&fixture)?;
        report::run(&path, week, entries, Mode::Fixture, &mut |_| {
            Ok(response.clone())
        })
    } else {
        let client = api_key()
            .ok_or(ProviderError::Invalid(
                "Задайте PERPLEXITY_API_KEY для обращения к Perplexity.",
            ))
            .and_then(Perplexity::new)
            .map_err(|error| error.to_string())?;
        report::run(&path, week, entries, Mode::Live, &mut |query| {
            send(agent_request(&client, query))
        })
    }?;
    println!("{}", path.with_extension("md").display());
    Ok(success)
}

fn main() -> ExitCode {
    let args = Args::parse();
    let week = iso_week(&berlin_now());
    match run(args, &week, Path::new(QUERIES), ApiKey::from_env, &mut send) {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::FAILURE,
        Err(message) => {
            eprintln!("{message}");
            ExitCode::from(2)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    const WEEK: &str = "2026-W50";

    #[test]
    fn live_batch_stops_after_rate_limit_and_checkpoints_without_credentials() {
        let directory = tempfile::tempdir().unwrap();
        let mut calls = 0;
        let args = || Args {
            live: true,
            fixture: None,
            output_dir: Some(directory.path().to_owned()),
        };
        let mut dispatch = |request: RequestBuilder| {
            calls += 1;
            let request = request.build().unwrap();
            assert_eq!(request.headers()["authorization"], "Bearer private-token");
            Err(ProviderError::Http(429))
        };
        let queries = directory.path().join("queries");
        let key = || ApiKey::parse("private-token");
        fs::write(&queries, "{}").unwrap();
        let err = run(args(), WEEK, &queries, key, &mut dispatch).unwrap_err();
        assert!(err.contains("Не удалось прочитать JSON"));
        let queries = Path::new(QUERIES);
        let err = run(args(), WEEK, queries, Option::default, &mut dispatch).unwrap_err();
        assert!(err.contains("PERPLEXITY_API_KEY"));
        let success = run(args(), WEEK, queries, key, &mut dispatch).unwrap();
        assert!(!success);
        assert_eq!(calls, 1);
        let report = directory.path().join(format!("perplexity-{WEEK}.json"));
        let data: Value = read_json(&report).unwrap();
        assert_eq!(data["week"], WEEK);
        assert_eq!(data["model"], MODEL);
        let rows = data["results"].as_array().unwrap();
        assert!(rows.len() > 1);
        assert_eq!(rows[0]["status"], "error");
        assert!(rows[1..].iter().all(|row| row["status"] == "skipped"));
        for path in [report.with_extension("md"), report] {
            assert!(!fs::read_to_string(path).unwrap().contains("private-token"));
        }
    }

    #[test]
    fn refuses_undefined_output_and_unresolvable_or_public_directories() {
        use std::os::unix::fs::symlink;

        assert_eq!(private_directory(None, &[SITE_ROOT]), Err(WRITE_ERROR));
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("report");
        assert_eq!(
            private_directory(Some(path.clone()), &[""]),
            Err(WRITE_ERROR)
        );
        assert!(!path.exists());
        symlink(directory.path().join("unknown"), &path).unwrap();
        assert_eq!(private_directory(Some(path), &[]), Err(WRITE_ERROR));
        let public = directory.path().join("public");
        symlink(SITE_ROOT, &public).unwrap();
        let err = private_directory(Some(public), &[SITE_ROOT]).unwrap_err();
        assert!(err.contains("публичного сайта"));
    }

    #[test]
    fn fixture_writes_require_an_exclusive_lock_and_preserve_prior_results_on_error() {
        let temp = tempfile::tempdir().unwrap();
        let fixture = temp.path().join("response");
        let check = |output: &Path| {
            run(
                Args {
                    live: false,
                    fixture: Some(fixture.clone()),
                    output_dir: Some(output.to_owned()),
                },
                WEEK,
                Path::new(QUERIES),
                Option::default,
                &mut send,
            )
        };
        assert!(check(temp.path()).unwrap_err().contains("JSON"));
        fs::write(&fixture, include_str!("../example-response.json")).unwrap();
        assert_eq!(check(&fixture).unwrap_err(), WRITE_ERROR);
        assert!(check(temp.path()).unwrap());
        let report = temp.path().join(format!("fixture-{WEEK}.json"));
        let lock_path = report.with_extension("lock");
        let original = fs::read(&report).unwrap();
        let lock = fs::File::open(&lock_path).unwrap();
        lock.lock().unwrap();
        assert!(check(temp.path()).unwrap_err().contains("уже выполняется"));
        drop(lock);
        fs::remove_file(&lock_path).unwrap();
        fs::create_dir(&lock_path).unwrap();
        assert_eq!(check(temp.path()).unwrap_err(), WRITE_ERROR);
        assert_eq!(fs::read(&report).unwrap(), original);

        fs::remove_dir(&lock_path).unwrap();
        fs::remove_file(&report).unwrap();
        fs::create_dir(&report).unwrap();
        assert_eq!(check(temp.path()).unwrap_err(), WRITE_ERROR);
    }

    #[test]
    fn lock_errors_dont_disclose_os_details() {
        let error = TryLockError::Error(io::Error::other("private report path"));
        assert_eq!(lock_error(error), WRITE_ERROR);
    }

    #[test]
    fn agent_request_is_authenticated_and_requires_search() {
        let client = Perplexity::new(ApiKey::parse("  test-token  ").unwrap()).unwrap();
        let request = agent_request(&client, "Тестовый запрос").build().unwrap();
        assert_eq!(request.url().as_str(), "https://api.perplexity.ai/v1/agent");
        assert_eq!(request.headers()["authorization"], "Bearer test-token");
        assert!(request.headers()["authorization"].is_sensitive());
        assert_eq!(request.timeout(), Some(&Duration::from_secs(40)));
        let payload: Value =
            serde_json::from_slice(request.body().unwrap().as_bytes().unwrap()).unwrap();
        assert_eq!(payload["model"], MODEL);
        assert_eq!(payload["input"], "Тестовый запрос");
        assert_eq!(payload["tool_choice"], "required");
        assert_eq!(payload["tools"][0]["type"], "web_search");
        assert_eq!(payload["store"], false);
    }
}
