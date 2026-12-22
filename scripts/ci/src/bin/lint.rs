use anyhow::{Context, Result, bail, ensure};
use olga_ci::{
    enter_site, run,
    rust::{self, Task},
};
use std::env;
use std::path::{Path, PathBuf};
use std::process::Command;
use walkdir::WalkDir;

fn site_pages(root: &Path) -> Result<Vec<PathBuf>> {
    let mut pages = Vec::new();
    for entry in WalkDir::new(root)
        .max_depth(3)
        .into_iter()
        .filter_entry(|entry| entry.file_name() != "node_modules")
    {
        let entry = entry?;
        if entry.file_name() == "index.html" && entry.file_type().is_file() {
            pages.push(entry.into_path());
        }
    }
    pages.sort();
    ensure!(
        !pages.is_empty(),
        "no index.html files under {}",
        root.display()
    );
    Ok(pages)
}

fn check_links(root: &Path) -> Result<()> {
    run(Command::new("lychee")
        .args(["--offline", "--index-files", "index.html", "--base-url"])
        .arg(root)
        .args(site_pages(root)?))
}

fn service_files(dir: &Path) -> impl Iterator<Item = (&'static str, PathBuf)> {
    ["olga-mcp", "olga-telegram-bot"]
        .into_iter()
        .map(move |name| (name, dir.join(format!("{name}.service"))))
        .filter(|(name, file)| *name == "olga-mcp" || file.exists())
}

fn check_services() -> Result<()> {
    run(Command::new("caddy").args([
        "validate",
        "--config",
        "/etc/caddy/Caddyfile",
        "--adapter",
        "caddyfile",
    ]))?;
    for (service, file) in service_files(Path::new("/etc/systemd/system")) {
        let output = Command::new("systemd-analyze")
            .arg("verify")
            .arg(&file)
            .output()
            .context("running systemd-analyze verify")?;
        let log = format!(
            "{}{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        ensure!(
            output.status.success() && !log.to_lowercase().contains(service),
            "systemd verification failed for {}\n{log}",
            file.display()
        );
    }
    Ok(())
}

fn main() -> Result<()> {
    let mut check_host = false;
    let mut check_rattle = false;
    for arg in env::args().skip(1) {
        match arg.as_str() {
            "--check-host" => check_host = true,
            "--rattle" => check_rattle = true,
            "--help" | "-h" => {
                println!("Usage: lint [--check-host] [--rattle]");
                return Ok(());
            }
            _ => bail!("unknown option {arg}"),
        }
    }

    let root = enter_site();
    if check_rattle {
        println!("==> Rattle proofs");
        run(Command::new("npm").args(["run", "check:rattle"]))?;
    }
    println!("==> ESLint");
    run(Command::new("eslint").args([
        "--config",
        "eslint.config.mjs",
        "app.js",
        "tools.js",
        "mcp-server",
        "scripts",
        "tests",
        "eslint.config.mjs",
    ]))?;
    println!("==> Oxlint, spelling and Rust dependencies");
    for check in ["lint:oxlint", "lint:spelling", "lint:deps"] {
        run(Command::new("npm").args(["run", check]))?;
    }
    println!("==> Site, CSP and editorial audit");
    run(Command::new("npm").args(["run", "check:site"]))?;
    run(Command::new("npm").args(["run", "lint:editorial"]))?;
    println!("==> Lychee offline link check");
    check_links(root)?;
    rust::execute(root, Task::Check, None)?;
    println!("==> MCP server, Telegram bot and frontend tests");
    run(Command::new("npm").arg("test"))?;
    rust::execute(root, Task::Test, None)?;
    println!("==> Rust SEO/GEO/E-E-A-T/YMYL audit");
    run(Command::new("cargo")
        .args([
            "run",
            "--release",
            "--quiet",
            "--locked",
            "--manifest-path",
            "scripts/olga-lint/Cargo.toml",
            "--",
            "--root",
        ])
        .arg(root)
        .arg("--quiet"))?;

    if check_host {
        println!("==> Caddyfile and systemd services");
        check_services()?;
    }
    println!("All checks passed.");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn only_the_bot_service_is_optional() {
        let services = tempfile::tempdir().unwrap();
        let files = || {
            service_files(services.path())
                .map(|(_, file)| file)
                .collect::<Vec<_>>()
        };
        let mcp = services.path().join("olga-mcp.service");
        let bot = services.path().join("olga-telegram-bot.service");
        assert_eq!(files(), std::slice::from_ref(&mcp));
        fs::write(&bot, "").unwrap();
        assert_eq!(files(), [mcp, bot]);
    }

    #[test]
    fn reports_an_inaccessible_site_root_instead_of_an_empty_site() {
        let site = tempfile::tempdir().unwrap();
        let missing = site.path().join("missing");
        let error = site_pages(&missing).unwrap_err();
        let walk = error.downcast_ref::<walkdir::Error>().unwrap();
        assert_eq!(walk.path(), Some(missing.as_path()));
        assert_eq!(
            walk.io_error().unwrap().kind(),
            std::io::ErrorKind::NotFound
        );
    }

    #[test]
    fn checks_sorted_site_pages_only() {
        let site = tempfile::tempdir().unwrap();
        let root = site.path();
        assert!(
            check_links(root)
                .unwrap_err()
                .to_string()
                .contains("no index.html")
        );
        for path in [
            "courses/body",
            "courses/body/deep",
            "node_modules/other",
            "about",
        ] {
            fs::create_dir_all(root.join(path)).unwrap();
            fs::write(root.join(path).join("index.html"), "").unwrap();
        }
        fs::write(root.join("index.html"), "").unwrap();
        assert_eq!(
            site_pages(root).unwrap(),
            ["about/index.html", "courses/body/index.html", "index.html"].map(|p| root.join(p))
        );
    }
}
