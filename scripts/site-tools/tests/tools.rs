//! Exercise the real CLIs, with local stand-ins for the optional encoders.
#[path = "support/postgres.rs"]
mod postgres;

use anyhow::Result;
use postgres::TestSchema;
use serde_json::json;
use site_tools::{catalog, run_filter};
use std::path::Path;
use std::process::{Command, Output};
use std::{env, fs};

fn executable(path: &Path, script: &str) -> Result<()> {
    // Written by a child process: a descriptor open here could be inherited by a process
    // that another test forks, and running the script would fail with "Text file busy".
    let status = Command::new("sh")
        .args(["-c", r#"printf '%s\n' "$2" > "$1" && chmod 755 "$1""#, "sh"])
        .arg(path)
        .arg(format!("#!/bin/sh\nset -eu\n{script}"))
        .status()?;
    anyhow::ensure!(status.success(), "writing {}", path.display());
    Ok(())
}

fn stderr(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

#[test]
fn filters_report_spawn_failures_and_output_errors() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    let err = run_filter(root, "./missing", &[], b"").unwrap_err();
    assert!(err.to_string().contains("starting"));
    let err = run_filter(root, "sh", &["-c", "exit 5"], b"").unwrap_err();
    assert!(err.to_string().contains("exited"));
    let err = run_filter(root, "true", &[], &vec![0; 2 * 1024 * 1024]).unwrap_err();
    assert_eq!(
        err.downcast_ref::<std::io::Error>().unwrap().kind(),
        std::io::ErrorKind::BrokenPipe
    );
    Ok(())
}

#[test]
fn catalog_protocol_preserves_large_unicode_values_and_reports_invalid_output() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    fs::create_dir(root.join("mcp-server"))?;
    fs::write(
        root.join("mcp-server/catalog.mjs"),
        r#"
          export function echo(value) { return value; }
          export function fail() { process.exit(1); }
          export function loadCatalog() { console.log('not json'); }
        "#,
    )?;
    let input = "🌿Текст".repeat(16384);
    let response = catalog::call(root, "catalog", "echo", json!([input]))?;
    assert_eq!(response, input);
    let err = catalog::load_catalog(root).unwrap_err();
    assert_eq!(err.to_string(), "reading catalog.loadCatalog");
    let err = catalog::call(root, "catalog", "fail", json!([])).unwrap_err();
    assert_eq!(err.to_string(), "MCP catalog.fail failed");
    Ok(())
}

#[test]
fn catalog_batch_preserves_call_order_and_null_results() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    fs::create_dir(root.join("mcp-server"))?;
    fs::write(
        root.join("mcp-server/catalog.mjs"),
        r#"
          const items = [];
          export async function add(...names) {
            await Promise.resolve();
            items.push(...names);
          }
          export function list() { return [...items]; }
        "#,
    )?;
    let results = catalog::call_all(
        root,
        "catalog",
        &[
            ("list", json!([])),
            ("add", json!(["Курс", "Практика"])),
            ("list", json!([])),
        ],
    )?;
    assert_eq!(
        results,
        [json!([]), json!(null), json!(["Курс", "Практика"])]
    );
    let err = catalog::call_all(
        root,
        "catalog",
        &[("list", json!([])), ("missing", json!([]))],
    )
    .unwrap_err();
    assert_eq!(err.to_string(), "MCP catalog.list, missing failed");
    Ok(())
}

#[test]
fn guide_compiler_receives_all_practices_and_propagates_errors() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let compiler = tmp.path().join("typst");
    let captured = tmp.path().join("captured.typ");
    // Only read the intermediate Typst source. Never write to the deployed PDF.
    executable(
        &compiler,
        r#"
        test "$1" = compile
        test "$2" = -
        test "${3##*/}" = 5-ezhednevnyh-praktik.pdf
        cat > "$CAPTURE"
    "#,
    )?;
    let db = TestSchema::with_catalog();
    let mut cmd = db.command(env!("CARGO_BIN_EXE_build-pdf"));
    cmd.env("TYPST_BIN", &compiler).env("CAPTURE", &captured);
    let output = cmd.output()?;
    assert!(output.status.success(), "{}", stderr(&output));
    let source = fs::read_to_string(&captured)?;
    assert_eq!(source.matches("ПРАКТИКА ").count(), 5);
    assert_eq!(source.matches("  + ").count(), 15);
    assert_eq!(source.matches("#breath-timer").count(), 1);
    assert!(source.contains("/courses/"));
    let unavailable = cmd
        .env("TYPST_BIN", tmp.path().join("missing-compiler"))
        .output()?;
    assert!(!unavailable.status.success());
    assert!(stderr(&unavailable).contains("set TYPST_BIN"));
    executable(&compiler, "exit 2")?;
    let path = env::join_paths(
        std::iter::once(tmp.path().to_owned())
            .chain(env::split_paths(&env::var_os("PATH").unwrap())),
    )?;
    let failed = cmd.env_remove("TYPST_BIN").env("PATH", path).output()?;
    assert!(!failed.status.success());
    assert!(stderr(&failed).contains("Typst failed"));

    // Missing public copy must abort the build before invoking Typst.
    db.sql("DELETE FROM site_copy WHERE section = 'guide' AND key = 'title'");
    let incomplete = cmd.output()?;
    assert!(!incomplete.status.success());
    assert!(stderr(&incomplete).contains("Missing catalog field title"));

    executable(
        &tmp.path().join("node"),
        r#"
        request=$(cat)
        case "$request" in
            *loadSiteContentFromDb*)
                if [ -n "${COPY_UNAVAILABLE:-}" ]; then exit 1; fi
                printf '%s' '[{"copy":{"guide":{"practice":"Practice","how":"Steps","link":"Read"}}}]'
                ;;
            *)
                printf '%s' "$request" > "$CAPTURE"
                printf '%s' '[{"dailyPractices":[{"slug":"extra","description":"Optional","number":"06","title":"New","pageUrl":"/new/"},{}]}]'
                ;;
        esac
    "#,
    )?;
    let invalid = cmd.env_remove("COPY_UNAVAILABLE").output()?;
    assert!(!invalid.status.success());
    assert!(
        stderr(&invalid).contains("Missing catalog field slug"),
        "{}",
        stderr(&invalid)
    );
    let request: serde_json::Value = serde_json::from_slice(&fs::read(&captured)?)?;
    assert_eq!(request, json!([["loadCatalog", []]]));
    let failed = cmd.env("COPY_UNAVAILABLE", "1").output()?;
    assert!(!failed.status.success());
    assert!(stderr(&failed).contains("MCP db.loadSiteContentFromDb failed"));
    executable(&tmp.path().join("node"), "cat >/dev/null; exit 1")?;
    let failed = cmd.output()?;
    assert!(!failed.status.success());
    assert!(stderr(&failed).contains("MCP catalog.loadCatalog failed"));
    Ok(())
}

#[test]
fn image_cli_stages_retries_and_preserves_immutable_assets() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    let out = root.join("output");
    fs::create_dir(&out)?;
    fs::write(out.join("body-320.avif"), "deployed")?;
    let collision = Command::new(env!("CARGO_BIN_EXE_optimize-images"))
        .arg(root)
        .arg(out.join("body-320.avif"))
        .env("PATH", root)
        .output()?;
    assert!(!collision.status.success());
    assert_eq!(fs::read_to_string(out.join("body-320.avif"))?, "deployed");

    let mut cmd = Command::new(env!("CARGO_BIN_EXE_optimize-images"));
    cmd.args([root, &out]).env("PATH", root);
    let unavailable = cmd.output()?;
    assert!(!unavailable.status.success());
    assert!(stderr(&unavailable).contains("ImageMagick (magick) is required"));
    assert_eq!(fs::read_dir(&out)?.count(), 1);
    executable(
        &root.join("magick"),
        r#"
        if [ "$1" = identify ]; then
            if [ "$SCENARIO" = identify ]; then echo "invalid input" >&2; exit 1; fi
            if [ "$SCENARIO" = malformed ]; then echo "not-a-number"; exit 0; fi
            if [ "$SCENARIO" = invalid-utf8 ]; then printf '\377'; exit 0; fi
            echo 320
            exit 0
        fi
        for target in "$@"; do :; done
        if [ "$SCENARIO" = blocked ]; then /bin/mkdir -p "$BLOCKED/keep"; fi
        case "$SCENARIO $*" in
            "no-output "*avif) exit 0 ;;
            "encode "*avif) exit 1 ;;
            "oversize "*|*"-quality 80 "*) printf '%200000s' '' > "$target" ;;
            *webp:target-size=*"-quality 78 "*) printf 'retry' > "$target" ;;
            *"-quality 58 "*avif) printf 'avif' > "$target" ;;
            *) exit 2 ;;
        esac
    "#,
    )?;
    for (scenario, reason) in [
        ("identify", "invalid input"),
        ("malformed", "invalid digit"),
        ("invalid-utf8", "invalid digit"),
        ("encode", "failed to encode"),
        ("oversize", "Could not encode"),
    ] {
        let failed = cmd.env("SCENARIO", scenario).output()?;
        assert!(!failed.status.success());
        assert!(stderr(&failed).contains(reason), "{}", stderr(&failed));
        assert_eq!(fs::read_dir(&out)?.count(), 1);
    }
    // A successful exit without an AVIF must not publish the already staged WebP.
    let missing = cmd.env("SCENARIO", "no-output").output()?;
    assert!(!missing.status.success());
    assert_eq!(fs::read_dir(&out)?.count(), 1);
    // The target path becomes occupied while ImageMagick is running.
    let blocked = out.join("sunset-hero-320.webp");
    let failed = cmd
        .env("SCENARIO", "blocked")
        .env("BLOCKED", &blocked)
        .output()?;
    assert!(!failed.status.success(), "{}", stderr(&failed));
    fs::remove_dir_all(&blocked)?;
    let output = cmd.env("SCENARIO", "ok").output()?;
    assert!(output.status.success(), "{}", stderr(&output));
    assert_eq!(fs::read_to_string(out.join("body-320.avif"))?, "deployed");
    assert_eq!(fs::read_to_string(out.join("body-320.webp"))?, "retry");
    assert_eq!(fs::read_to_string(out.join("energy-320.avif"))?, "avif");
    assert!(!out.join("body-360.webp").exists());
    Ok(())
}

#[test]
fn image_cli_reports_a_vanished_magick_and_a_read_only_directory() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    let run = |output: &Path| {
        Command::new(env!("CARGO_BIN_EXE_optimize-images"))
            .args([root, output])
            .env("PATH", root)
            .output()
    };
    executable(&root.join("magick"), "/bin/rm \"$0\"; echo 320")?;
    let vanished = run(&root.join("output"))?;
    assert!(stderr(&vanished).contains("No such file"));
    // /proc exists, but nobody can create a staging directory there.
    assert!(stderr(&run(Path::new("/proc"))?).contains(".image-stage-"));
    Ok(())
}

#[test]
fn preview_reports_an_occupied_port() -> Result<()> {
    let occupied = std::net::TcpListener::bind(("127.0.0.1", 0))?;
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_preview"));
    let invalid = cmd.env("PORT", "invalid").output()?;
    assert!(!invalid.status.success());
    assert!(stderr(&invalid).contains("invalid digit"));
    let output = cmd
        .env("PORT", occupied.local_addr()?.port().to_string())
        .output()?;
    assert!(!output.status.success());
    let addr = occupied.local_addr()?;
    assert!(stderr(&output).contains(&format!("binding preview to {addr}")));
    Ok(())
}
