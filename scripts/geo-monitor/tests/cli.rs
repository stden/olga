use std::fs::{self, File};
use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::Path;
use std::process::Command;

use olga_geo_monitor::{berlin_now, iso_week};
use serde_json::Value;

const EXAMPLE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/example-response.json");

fn command() -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_olga-geo-monitor"));
    command.env_remove("PERPLEXITY_API_KEY");
    command
}

fn fixture(directory: &Path) -> Command {
    let mut cmd = command();
    cmd.args(["--fixture", EXAMPLE, "--output-dir"])
        .arg(directory);
    cmd
}

fn expect_error(cmd: &mut Command, code: i32, message: &str) {
    let output = cmd.output().unwrap();
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert_eq!(output.status.code(), Some(code), "{stderr}");
    assert!(stderr.contains(message), "{stderr}");
}

#[test]
fn fixture_separates_retrieval_and_citation_and_checks_local_html() {
    let temp = tempfile::tempdir().unwrap();
    let result = command()
        .args(["--fixture", EXAMPLE])
        .env("XDG_STATE_HOME", temp.path())
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    let output = String::from_utf8(result.stdout).unwrap();
    let markdown = Path::new(output.trim());
    assert_eq!(
        markdown.parent().unwrap(),
        temp.path().join("olga-geo-monitor")
    );
    assert!(markdown.is_file());
    assert!(
        markdown
            .file_name()
            .unwrap()
            .to_string_lossy()
            .starts_with("fixture-")
    );
    let path = markdown.with_extension("json");
    let report: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    assert_eq!(report["results"].as_array().unwrap().len(), 1);
    let row = &report["results"][0];
    assert_eq!(row["status"], "checked");
    assert_eq!(row["site_citations"], serde_json::json!([]));
    assert_eq!(
        row["site_search_results"],
        serde_json::json!(["http://osancara.com/practices/dnevnik-nablyudeniy/"])
    );
    assert_eq!(row["domain_in_answer"], false);
    assert!(!row["page_structure"]["h1"].as_array().unwrap().is_empty());
    for file in [markdown, path.as_path(), markdown.parent().unwrap()] {
        assert_eq!(fs::metadata(file).unwrap().permissions().mode() & 0o077, 0);
    }
}

#[test]
fn empty_xdg_path_falls_back_to_the_users_state_directory() {
    let temp = tempfile::tempdir().unwrap();
    let output = command()
        .args(["--fixture", EXAMPLE])
        .env("XDG_STATE_HOME", "")
        .env("HOME", temp.path())
        .output()
        .unwrap();
    assert!(output.status.success());
    let markdown = String::from_utf8(output.stdout).unwrap();
    let path = Path::new(markdown.trim());
    assert_eq!(
        path.parent().unwrap(),
        temp.path().join(".local/state/olga-geo-monitor")
    );
    assert!(path.is_file());
}

#[test]
fn refuses_public_paths_even_through_symlinks() {
    let temp = tempfile::tempdir().unwrap();
    let alias = temp.path().join("site");
    symlink(env!("CARGO_MANIFEST_DIR"), &alias).unwrap();
    for dir in [
        Path::new("/srv/olga/reports").to_owned(),
        alias.join("../reports"),
    ] {
        expect_error(
            &mut fixture(&dir),
            2,
            "за пределами каталога публичного сайта",
        );
    }
}

#[test]
fn reports_lock_conflicts_and_io_failures() {
    let temp = tempfile::tempdir().unwrap();
    let week = iso_week(&berlin_now());
    let lock = File::create(temp.path().join(format!("fixture-{week}.lock"))).unwrap();
    lock.lock().unwrap();
    expect_error(&mut fixture(temp.path()), 2, "уже выполняется");
    let blocker = temp.path().join("file");
    fs::write(&blocker, "file").unwrap();
    expect_error(
        &mut fixture(&blocker.join("reports")),
        2,
        "Не удалось записать отчёт",
    );
}

#[test]
fn rejects_missing_and_corrupt_json_and_marks_incomplete_responses() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("invalid.json");
    let mut command = command();
    command
        .arg("--fixture")
        .arg(&path)
        .arg("--output-dir")
        .arg(temp.path());
    expect_error(&mut command, 2, "Не удалось прочитать JSON");
    fs::write(&path, "{not-json").unwrap();
    expect_error(&mut command, 2, "Не удалось прочитать JSON");
    fs::write(&path, r#"{"status":"in_progress"}"#).unwrap();
    let output = command.output().unwrap();
    assert_eq!(output.status.code(), Some(1));
    let markdown = String::from_utf8(output.stdout).unwrap();
    assert!(
        fs::read_to_string(markdown.trim())
            .unwrap()
            .contains("завершённый ответ")
    );
}

#[test]
fn requires_an_explicit_mode_and_an_api_key_for_paid_requests() {
    let temp = tempfile::tempdir().unwrap();
    assert_eq!(command().output().unwrap().status.code(), Some(2));
    assert_eq!(
        fixture(temp.path())
            .arg("--live")
            .output()
            .unwrap()
            .status
            .code(),
        Some(2)
    );
    expect_error(
        command()
            .arg("--live")
            .arg("--output-dir")
            .arg(temp.path())
            .env("PERPLEXITY_API_KEY", "  "),
        2,
        "PERPLEXITY_API_KEY",
    );
    expect_error(
        Command::new(env!("CARGO_BIN_EXE_check-ai-mentions")).env_remove("PERPLEXITY_API_KEY"),
        1,
        "Задайте переменную окружения PERPLEXITY_API_KEY",
    );
}
