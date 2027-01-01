use std::fs;
use std::process::Command;

const RUST: &str = env!("CARGO_BIN_EXE_rust-tools");
const LINT: &str = env!("CARGO_BIN_EXE_lint");
const E2E: &str = env!("CARGO_BIN_EXE_ci-e2e");

// Only child processes see this PATH. Never run real host checks, recursive
// Cargo builds or network clients when exercising the two orchestration CLIs.
struct Tools(tempfile::TempDir);

impl Tools {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        // A committed file: a script written here could still be open in a process
        // forked by another test, and running it would fail with "Text file busy".
        let driver = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/driver.sh");
        for name in [
            "npm",
            "eslint",
            "lychee",
            "cargo",
            "systemd-analyze",
            "openssl",
            "node",
            "caddy",
            "curl",
        ] {
            std::os::unix::fs::symlink(driver, dir.path().join(name)).unwrap();
        }
        Self(dir)
    }

    fn command(&self, binary: &str) -> Command {
        let mut cmd = Command::new(binary);
        cmd.env("PATH", self.0.path())
            .env("LOG", self.0.path().join("commands"))
            .env("FAIL", "")
            .env_remove("TRACE_RUST")
            .env_remove("LIVE_ORIGIN");
        cmd
    }

    fn log(&self) -> String {
        fs::read_to_string(self.0.path().join("commands")).unwrap()
    }
}

fn output(cmd: &mut Command, success: bool) -> String {
    let output = cmd.output().unwrap();
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(output.status.success(), success, "{text}");
    text
}

#[test]
fn rust_tools_reject_invalid_actions_and_unrecognized_crates_before_running_cargo() {
    let tools = Tools::new();
    for flag in ["--help", "-h"] {
        assert!(output(tools.command(RUST).arg(flag), true).contains("Usage: rust-tools"));
    }
    for args in [vec![], vec!["fix"], vec!["check", "ci", "bogus"]] {
        assert!(output(tools.command(RUST).args(args), false).contains("Usage: rust-tools"));
    }
    for name in ["missing", "../build", "build/", ""] {
        assert!(
            output(tools.command(RUST).args(["fmt", name]), false).contains("unknown Rust crate")
        );
    }
    assert!(!tools.0.path().join("commands").exists());
}

#[test]
fn rust_tools_run_only_the_selected_task_in_the_crate_directory() {
    for (task, expected) in [
        (
            "check",
            "ci: fmt --check\nci: check-clippy\nci: doc --locked --no-deps\n",
        ),
        ("fmt", "ci: fmt\n"),
        ("test", "ci: test --quiet --locked\n"),
        (
            "coverage",
            "ci: check-coverage\nci: llvm-cov report --include-build-script --json\n",
        ),
    ] {
        let tools = Tools::new();
        output(
            tools
                .command(RUST)
                .args([task, "ci"])
                .env("TRACE_RUST", "1"),
            true,
        );
        assert_eq!(tools.log(), expected);
    }
}

#[test]
fn uncovered_regions_and_unreadable_reports_fail_the_coverage_task() {
    for (failure, hits, reason) in [
        ("", "0", "uncovered regions:\na.rs:7:3"),
        ("report", "1", "reading the coverage report"),
        ("vanished", "1", "reading the coverage report"),
    ] {
        let tools = Tools::new();
        let mut cmd = tools.command(RUST);
        cmd.args(["coverage", "ci"])
            .env("FAIL", failure)
            .env("HITS", hits);
        let text = output(&mut cmd, false);
        assert!(text.contains(reason), "{failure}: {text}");
    }
}

fn crate_names() -> Vec<String> {
    let mut names: Vec<_> = fs::read_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/.."))
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|dir| dir.join("Cargo.toml").is_file())
        .map(|dir| dir.file_name().unwrap().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

#[test]
fn rust_tools_check_every_package_and_stop_on_first_error() {
    let tools = Tools::new();
    output(tools.command(RUST).arg("fmt").env("TRACE_RUST", "1"), true);
    let expected: String = crate_names()
        .iter()
        .map(|name| format!("{name}: fmt\n"))
        .collect();
    assert_eq!(tools.log(), expected);
    for (task, failure) in [
        ("fmt", "cargo fmt"),
        ("check", "cargo fmt"),
        ("check", "cargo check-clippy"),
        ("check", "cargo doc"),
        ("test", "cargo test"),
        ("coverage", "cargo check-coverage"),
    ] {
        let tools = Tools::new();
        let text = output(tools.command(RUST).arg(task).env("FAIL", failure), false);
        assert!(text.contains("failed"), "{text}");
        let log = tools.log();
        assert_eq!(
            log.lines().filter(|line| line.starts_with(failure)).count(),
            1
        );
        assert!(log.lines().last().unwrap().starts_with(failure));
    }
}

#[test]
fn lint_handles_options_and_checks_all_crates_in_order() {
    let tools = Tools::new();
    assert!(output(tools.command(LINT).arg("-h"), true).contains("Usage: lint"));
    assert!(output(tools.command(LINT).arg("--bad"), false).contains("unknown option --bad"));
    let result = output(
        tools
            .command(LINT)
            .args(["--rattle", "--check-host"])
            .env("TRACE_RUST", "1"),
        true,
    );
    assert!(result.contains("All checks passed"));
    let log = tools.log();
    assert!(log.starts_with("npm run check:rattle\neslint --config"));
    assert!(log.contains("lychee --offline"));
    let (checks, tests) = log.split_once("npm test\n").unwrap();
    let mut commands = tests.lines();
    for name in crate_names() {
        assert!(checks.contains(&format!(
            "{name}: fmt --check\n{name}: check-clippy\n{name}: doc --locked --no-deps\n"
        )));
        assert_eq!(
            commands.next().unwrap(),
            format!("{name}: test --quiet --locked")
        );
    }
    assert!(log.contains("run --release"));
    assert!(log.contains("caddy validate"));
    assert!(log.contains("systemd-analyze verify /etc/systemd/system/olga-mcp.service"));
}

#[test]
fn default_lint_skips_host_checks_and_reports_a_missing_executable() {
    let tools = Tools::new();
    output(&mut tools.command(LINT), true);
    let log = tools.log();
    assert!(log.starts_with("eslint "));
    assert!(!log.contains("systemd-analyze"));
    assert!(!log.contains("caddy validate"));
    fs::remove_file(tools.0.path().join("eslint")).unwrap();
    let text = output(&mut tools.command(LINT), false);
    assert!(
        text.contains("starting") && text.contains("eslint"),
        "{text}"
    );
}

#[test]
fn lint_stops_on_failed_tools_interruption_and_service_diagnostics() {
    for (failure, message) in [
        ("eslint", "failed"),
        ("interrupt", "interrupted"),
        ("service", "systemd verification failed"),
    ] {
        let tools = Tools::new();
        let text = output(
            tools.command(LINT).arg("--check-host").env("FAIL", failure),
            false,
        );
        assert!(text.contains(message), "{text}");
        assert!(!text.contains("All checks passed"));
        let log = tools.log();
        assert!(log.starts_with("eslint "));
        if failure != "service" {
            assert!(!log.contains("check:site"));
        }
    }
}

#[test]
fn failed_checks_stop_lint_before_the_next_stage() {
    for stage in [
        "npm run check:rattle",
        "npm run lint:oxlint",
        "npm run lint:spelling",
        "npm run lint:deps",
        "npm run check:site",
        "npm run lint:editorial",
        "lychee",
        "cargo fmt",
        "cargo check-clippy",
        "cargo doc",
        "npm test",
        "cargo test",
        "cargo run",
        "caddy validate",
    ] {
        let tools = Tools::new();
        let text = output(
            tools
                .command(LINT)
                .args(["--rattle", "--check-host"])
                .env("FAIL", stage),
            false,
        );
        assert!(text.contains("failed"), "{stage}: {text}");
        let log = tools.log();
        let mut commands = log.lines();
        assert!(
            commands.any(|line| line.starts_with(stage)),
            "{stage}: {log}"
        );
        assert_eq!(commands.next(), None, "{stage}: {log}");
    }
}

#[test]
fn host_checks_report_a_missing_systemd_verifier() {
    let tools = Tools::new();
    fs::remove_file(tools.0.path().join("systemd-analyze")).unwrap();
    let text = output(tools.command(LINT).arg("--check-host"), false);
    assert!(text.contains("running systemd-analyze verify"), "{text}");
    assert!(tools.log().contains("caddy validate"));
}

#[test]
fn e2e_propagates_loopback_settings_and_cleans_up_certificates() {
    for (target, expected) in [
        (None, "scripts/telegram-bot-rs/target"),
        (Some("custom"), "custom"),
    ] {
        let tools = Tools::new();
        let mut cmd = tools.command(E2E);
        cmd.env_remove("CARGO_TARGET_DIR")
            .env("PLAYWRIGHT_BASE_URL", "unexpected")
            .env("PLAYWRIGHT_CANONICAL_ORIGIN", "unexpected");
        if let Some(target) = target {
            cmd.env("CARGO_TARGET_DIR", target);
        }
        output(&mut cmd, true);
        let log = tools.log();
        assert!(log.contains("https://localhost:8443/mcp/health"));
        assert!(log.contains("cargo build --locked"));
        assert!(log.contains("npm run test:browser"));
        assert!(log.contains("npm run test:e2e:local"));
        assert!(log.contains("node tests/live.e2e.spec.mjs"));
        assert!(log.contains("node --test tests/bot-cli.e2e.mjs"));
        let settings: Vec<_> = log
            .lines()
            .filter(|line| line.starts_with("env "))
            .collect();
        assert_eq!(settings.len(), 4);
        for line in settings {
            assert!(line.starts_with("env https://localhost:8443 http://127.0.0.1:41234 "));
            assert!(line.contains(&format!("{expected}/debug/olga-telegram-bot ")));
            assert!(line.contains("ungWv48Bz+pBQUDeXa4iI7ADYaOWF3qctBD/YfIAFa0="));
            let cert = line.split_once("Fa0= ").unwrap().1;
            assert!(cert.ends_with("/localhost.crt"));
            assert!(!std::path::Path::new(cert).parent().unwrap().exists());
        }
    }
}

#[test]
fn certificate_failure_prevents_starting_services() {
    for (step, reason) in [
        ("req", "cert-error"),
        ("no-pkey", "No such file"),
        ("pkey", "key-error"),
    ] {
        let tools = Tools::new();
        let text = output(tools.command(E2E).env("FAIL", step), false);
        assert!(text.contains(reason), "{text}");
        assert!(!tools.log().contains("node "));
    }
}

#[test]
fn e2e_requires_a_scratch_directory_before_creating_certificates() {
    let tools = Tools::new();
    let file = tempfile::NamedTempFile::new().unwrap();
    let text = output(tools.command(E2E).env("TMPDIR", file.path()), false);
    assert!(text.contains("olga-e2e-"), "{text}");
    assert!(!tools.0.path().join("commands").exists());
}

#[test]
fn missing_e2e_dependencies_stop_setup_and_clean_the_scratch_directory() {
    for (binary, reason) in [
        ("openssl", "creating HTTPS test certificate"),
        ("node", "tests/fixtures/mcp.mjs"),
        ("caddy", "tests/fixtures/Caddyfile"),
    ] {
        let tools = Tools::new();
        fs::remove_file(tools.0.path().join(binary)).unwrap();
        let scratch = tempfile::tempdir().unwrap();
        let text = output(tools.command(E2E).env("TMPDIR", scratch.path()), false);
        assert!(text.contains(reason), "{binary}: {text}");
        assert!(scratch.path().read_dir().unwrap().next().is_none());
    }
}

#[test]
fn e2e_stops_on_failed_services_and_tests_and_removes_private_files() {
    for (failure, reason, skipped) in [
        ("port", "invalid MCP port", "caddy run"),
        ("interrupt-mcp", "interrupted", "caddy run"),
        ("curl", "failed", "cargo build"),
        ("cargo build", "failed", "npm run"),
        ("npm run test:browser", "failed", "npm run test:e2e:local"),
        ("node tests/live.e2e.spec.mjs", "failed", "node --test"),
    ] {
        let tools = Tools::new();
        let scratch = tempfile::tempdir().unwrap();
        let text = output(
            tools
                .command(E2E)
                .env("TMPDIR", scratch.path())
                .env("FAIL", failure),
            false,
        );
        assert!(text.contains(reason), "{failure}: {text}");
        let log = tools.log();
        let stage = match failure {
            "port" | "interrupt-mcp" => "node tests/fixtures/mcp.mjs",
            _ => failure,
        };
        assert!(log.contains(stage), "{failure}: {log}");
        assert!(!log.contains(skipped), "{failure}: {log}");
        assert!(scratch.path().read_dir().unwrap().next().is_none());
    }
}
