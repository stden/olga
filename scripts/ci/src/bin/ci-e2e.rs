use anyhow::{Context, Result, bail, ensure};
use base64::{Engine, engine::general_purpose::STANDARD};
use olga_ci::{Process, check_interrupt, enter_site, run};
use sha2::{Digest, Sha256};
use std::env;
use std::io::{BufRead, BufReader};
use std::num::NonZeroU16;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

const HTTPS_PORT: &str = "8443";

fn create_certificate(cert: &Path, key: &Path) -> Result<String> {
    let output = Command::new("openssl")
        .args([
            "req",
            "-x509",
            "-newkey",
            "rsa:2048",
            "-nodes",
            "-days",
            "1",
            "-subj",
            "/CN=localhost",
            "-addext",
            "subjectAltName=DNS:localhost,DNS:olga.hara.center,IP:127.0.0.1",
            "-keyout",
        ])
        .arg(key)
        .arg("-out")
        .arg(cert)
        .output()
        .context("creating HTTPS test certificate")?;
    ensure!(
        output.status.success(),
        "openssl req failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );

    // Chrome accepts the SHA-256 digest of the DER-encoded SubjectPublicKeyInfo.
    let public = Command::new("openssl")
        .args(["pkey", "-pubout", "-outform", "DER", "-in"])
        .arg(key)
        .output()?;
    ensure!(
        public.status.success(),
        "openssl pkey failed: {}",
        String::from_utf8_lossy(&public.stderr)
    );
    Ok(STANDARD.encode(Sha256::digest(public.stdout)))
}

fn mcp_port(server: &mut Process, timeout: Duration) -> Result<NonZeroU16> {
    // The fixture prints its ephemeral port only after the listener is bound.
    let stdout = server.0.stdout.take().context("missing MCP stdout")?;
    let (sender, receiver) = mpsc::channel();
    thread::spawn(move || {
        let _ = sender.send(BufReader::new(stdout).lines().next());
    });
    let started = Instant::now();
    loop {
        check_interrupt()?;
        match receiver.recv_timeout(Duration::from_millis(100)) {
            Ok(Some(line)) => return line?.trim().parse().context("invalid MCP port"),
            Err(mpsc::RecvTimeoutError::Timeout) => {
                ensure!(
                    started.elapsed() < timeout,
                    "timed out waiting for MCP port"
                );
            }
            _ => bail!("MCP exited before reporting a port"),
        }
    }
}

fn main() -> Result<()> {
    let root = enter_site();
    let scratch = tempfile::Builder::new().prefix("olga-e2e-").tempdir()?;
    let cert = scratch.path().join("localhost.crt");
    let key = scratch.path().join("localhost.key");
    let spki = create_certificate(&cert, &key)?;
    let origin = format!("https://localhost:{HTTPS_PORT}");
    let target = env::var_os("CARGO_TARGET_DIR")
        .filter(|p| !p.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| root.join("scripts/telegram-bot-rs/target"));

    let mut mcp = Process::spawn(
        Command::new("node")
            .arg("tests/fixtures/mcp.mjs")
            .stdout(Stdio::piped()),
    )?;
    let port = mcp_port(&mut mcp, Duration::from_secs(10))?;
    let _caddy = Process::spawn(
        Command::new("caddy")
            .args([
                "run",
                "--config",
                "tests/fixtures/Caddyfile",
                "--adapter",
                "caddyfile",
            ])
            .env("OLGA_SITE_ROOT", root)
            .env("OLGA_TLS_CERT", &cert)
            .env("OLGA_TLS_KEY", &key)
            .env("XDG_DATA_HOME", scratch.path().join("data"))
            .env("XDG_CONFIG_HOME", scratch.path().join("config"))
            .env("MCP_TEST_PORT", port.to_string()),
    )?;
    run(Command::new("curl")
        .args([
            "--retry",
            "10",
            "--retry-connrefused",
            "--retry-delay",
            "1",
            "--fail",
            "--silent",
            "--show-error",
            "--cacert",
        ])
        .arg(&cert)
        .arg(format!("{origin}/mcp/health"))
        .stdout(Stdio::null()))?;

    run(Command::new("cargo")
        .args([
            "build",
            "--locked",
            "--manifest-path",
            "scripts/telegram-bot-rs/Cargo.toml",
            "--target-dir",
        ])
        .arg(&target))?;

    for (program, args) in [
        ("npm", &["run", "test:browser"][..]),
        ("npm", &["run", "test:e2e:local"]),
        ("node", &["tests/live.e2e.spec.mjs"]),
        ("node", &["--test", "tests/bot-cli.e2e.mjs"]),
    ] {
        run(Command::new(program)
            .args(args)
            .env("OLGA_SITE_ROOT", root)
            .env("OLGA_TEST_CERT_SPKI", &spki)
            .env("NODE_EXTRA_CA_CERTS", &cert)
            .env("CADDY_HTTPS_PORT", HTTPS_PORT)
            .env("LIVE_ORIGIN", &origin)
            .env("MCP_TEST_PORT", port.to_string())
            .env("MCP_LOCAL_URL", format!("http://127.0.0.1:{port}"))
            .env("OLGA_TEST_BOT_BIN", target.join("debug/olga-telegram-bot"))
            .env_remove("PLAYWRIGHT_BASE_URL")
            .env_remove("PLAYWRIGHT_CANONICAL_ORIGIN"))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_silent_mcp_server_times_out() {
        let mut service =
            Process::spawn(Command::new("sleep").arg("5").stdout(Stdio::piped())).unwrap();
        let err = mcp_port(&mut service, Duration::ZERO).unwrap_err();
        assert!(err.to_string().contains("timed out waiting for MCP port"));
    }

    #[test]
    fn reads_bound_port_and_reaps_service() {
        let mut service = Process::spawn(
            Command::new("node")
                .args(["-e", "console.log(1234); setInterval(() => {}, 60000)"])
                .stdout(Stdio::piped()),
        )
        .unwrap();
        assert_eq!(
            mcp_port(&mut service, Duration::from_secs(10))
                .unwrap()
                .get(),
            1234
        );
        let error = mcp_port(&mut service, Duration::ZERO).unwrap_err();
        assert_eq!(error.to_string(), "missing MCP stdout");
        let id = nix::unistd::Pid::from_raw(service.0.id() as i32);
        drop(service);
        assert_eq!(
            nix::sys::signal::kill(id, None),
            Err(nix::errno::Errno::ESRCH)
        );
    }

    #[test]
    fn reports_invalid_utf8_from_mcp_as_an_io_error() {
        let mut service =
            Process::spawn(Command::new("printf").arg(r"\377").stdout(Stdio::piped())).unwrap();
        let error = mcp_port(&mut service, Duration::from_secs(10)).unwrap_err();
        assert_eq!(
            error.downcast_ref::<std::io::Error>().unwrap().kind(),
            std::io::ErrorKind::InvalidData
        );
    }

    #[test]
    fn rejects_invalid_and_missing_ports() {
        for line in ["", "0", "99999", "not a port"] {
            let mut service =
                Process::spawn(Command::new("printf").arg(line).stdout(Stdio::piped())).unwrap();
            assert!(mcp_port(&mut service, Duration::from_secs(10)).is_err());
        }
    }
}
