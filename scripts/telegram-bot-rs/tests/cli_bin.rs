//! End-to-end tests of the compiled `olga-telegram-bot` binary: exit codes,
//! `--ask` mode and graceful SIGTERM / SIGINT shutdown of the polling loop.

mod support;

use std::process::{Command, Stdio};
use std::time::{Duration, Instant};
use support::{MockServer, TestDb, openai_reply, temp_dir};

const BIN: &str = env!("CARGO_BIN_EXE_olga-telegram-bot");

fn base_command() -> Command {
    let mut cmd = Command::new(BIN);
    for key in [
        "OPENAI_API_KEY",
        "OPENAI_BASE_URL",
        "OPENAI_MODEL",
        "LLMS_TXT_PATH",
        "DATABASE_URL",
        "TELEGRAM_BOT_TOKEN",
        "TELEGRAM_API_BASE",
        "GUIDE_PDF_PATH",
    ] {
        cmd.env_remove(key);
    }
    cmd
}

#[test]
fn binary_exit_codes_for_usage_and_missing_configuration() {
    let usage = base_command().arg("--ask").output().expect("run binary");
    assert_eq!(usage.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&usage.stderr).contains("Usage"));

    let no_key = base_command()
        .args(["--ask", "вопрос"])
        .output()
        .expect("run binary");
    assert_eq!(no_key.status.code(), Some(1));

    let no_token = base_command().output().expect("run binary");
    assert_eq!(no_token.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&no_token.stderr).contains("TELEGRAM_BOT_TOKEN"));
}

#[test]
fn binary_ask_mode_prints_sanitized_reply() {
    let mock = MockServer::fixed(200, &openai_reply("## Совет\n**Дышите** мягко ❤️"));
    let dir = temp_dir("bin-ask");
    let out = base_command()
        .args(["--ask", "Как", "расслабиться?"])
        .env("OPENAI_API_KEY", "sk-test")
        .env("OPENAI_BASE_URL", format!("{}/v1", mock.base))
        .output()
        .expect("run binary");
    assert!(out.status.success());
    assert_eq!(
        String::from_utf8_lossy(&out.stdout).trim(),
        "Совет\nДышите мягко ❤️"
    );
    std::fs::remove_dir_all(dir).ok();
}

async fn run_until_signal(signal: &str) {
    let db = TestDb::new().await;
    let mock = MockServer::fixed(200, r#"{"ok":true,"result":[]}"#);
    let dir = temp_dir("bin-signal");
    let mut child = base_command()
        .env("TELEGRAM_BOT_TOKEN", "T")
        .env("TELEGRAM_API_BASE", &mock.base)
        .env("DATABASE_URL", &db.url)
        .env("GUIDE_PDF_PATH", dir.join("guide.pdf"))
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn bot");

    let deadline = Instant::now() + Duration::from_secs(15);
    while mock.count("getUpdates") < 2 {
        assert!(Instant::now() < deadline, "bot never polled getUpdates");
        std::thread::sleep(Duration::from_millis(10));
    }

    let killed = Command::new("kill")
        .args([signal, &child.id().to_string()])
        .status()
        .expect("send signal");
    assert!(killed.success());

    let deadline = Instant::now() + Duration::from_secs(15);
    let status = loop {
        if let Some(status) = child.try_wait().expect("wait bot") {
            break status;
        }
        assert!(Instant::now() < deadline, "bot did not exit after {signal}");
        std::thread::sleep(Duration::from_millis(10));
    };
    let output = child.wait_with_output().expect("collect output");
    assert!(status.success(), "unexpected exit status {status:?}");
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("openai=disabled"));
    assert!(stderr.contains("shutting down cleanly"));
    std::fs::remove_dir_all(dir).ok();
}

#[tokio::test]
async fn binary_shuts_down_cleanly_on_sigterm() {
    run_until_signal("-TERM").await;
}

#[tokio::test]
async fn binary_shuts_down_cleanly_on_sigint() {
    run_until_signal("-INT").await;
}
