mod html;
mod json;
mod linters;
mod model;
#[cfg(test)]
mod test_support;

use std::collections::HashSet;
use std::io;
use std::path::PathBuf;
use std::process;
use std::time::Instant;

use model::{Category, LintContext, Severity};

#[derive(Debug, PartialEq, Eq)]
struct CliConfig {
    root: PathBuf,
    strict: bool,
    json: bool,
    quiet: bool,
    enabled: HashSet<Category>,
}

fn json_escape(input: &str) -> String {
    let mut out = String::with_capacity(input.len() + 2);
    out.push('"');
    for ch in input.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => {
                use std::fmt::Write as _;
                let _ = write!(out, "\\u{:04x}", c as u32);
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

fn parse_args(args: &[String]) -> Result<CliConfig, String> {
    let mut root = PathBuf::from("/srv/olga");
    let mut strict = false;
    let mut json = false;
    let mut quiet = false;
    let mut enabled: HashSet<Category> = Category::ALL.into_iter().collect();

    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--root" => {
                i += 1;
                let val = args
                    .get(i)
                    .ok_or_else(|| "Missing path after --root".to_string())?;
                root = PathBuf::from(val);
            }
            "--strict" => strict = true,
            "--json" => json = true,
            "--quiet" => quiet = true,
            "--only" => {
                i += 1;
                let csv = args
                    .get(i)
                    .ok_or_else(|| "Missing categories after --only".to_string())?;
                let mut set = HashSet::new();
                for part in csv.split(',') {
                    if part.trim().is_empty() {
                        continue;
                    }
                    let cat = Category::from_name(part)
                        .ok_or_else(|| format!("Unknown category \"{part}\" in --only"))?;
                    set.insert(cat);
                }
                if set.is_empty() {
                    return Err("No valid categories specified in --only".to_string());
                }
                enabled = set;
            }
            "-h" | "--help" => {
                return Err("USAGE: olga-lint [--root <dir>] [--strict] [--json] [--quiet] [--only ymyl,seo,schema,geo,eeat,content,media,a11y]".to_string());
            }
            other => {
                return Err(format!("Unknown argument: {other}"));
            }
        }
        i += 1;
    }

    Ok(CliConfig {
        root,
        strict,
        json,
        quiet,
        enabled,
    })
}

fn format_json_report(ctx: &LintContext, elapsed_ms: f64, strict: bool) -> String {
    let mut out = String::new();
    use std::fmt::Write as _;
    let _ = write!(
        out,
        "{{\"pages\":{},\"strict\":{},\"elapsed_ms\":{elapsed_ms:.2},\"summary\":{{\"passed\":{},\"errors\":{},\"warnings\":{},\"readiness_pct\":{:.2}}},\"categories\":{{",
        ctx.pages.len(),
        strict,
        ctx.total_passed(),
        ctx.total_errors(),
        ctx.total_warnings(),
        ctx.readiness_pct(),
    );
    let mut first_cat = true;
    for cat in Category::ALL {
        if !ctx.is_enabled(cat) {
            continue;
        }
        let s = ctx.stats.get(&cat).cloned().unwrap_or_default();
        if !first_cat {
            out.push(',');
        }
        first_cat = false;
        let _ = write!(
            out,
            "{}:{{\"passed\":{},\"errors\":{},\"warnings\":{}}}",
            json_escape(cat.as_str()),
            s.passed,
            s.errors,
            s.warnings,
        );
    }
    out.push_str("},\"findings\":[");
    for (idx, f) in ctx.findings.iter().enumerate() {
        if idx > 0 {
            out.push(',');
        }
        let _ = write!(
            out,
            "{{\"severity\":{},\"category\":{},\"rule\":{},\"file\":{},\"message\":{}}}",
            json_escape(f.severity.as_str()),
            json_escape(f.category.as_str()),
            json_escape(f.rule),
            json_escape(&f.file),
            json_escape(&f.message),
        );
    }
    out.push_str("]}");
    out
}

fn write_json_report(out: &mut dyn io::Write, ctx: &LintContext, elapsed_ms: f64, strict: bool) {
    let _ = writeln!(out, "{}", format_json_report(ctx, elapsed_ms, strict));
}

fn write_text_report(
    out: &mut dyn io::Write,
    err: &mut dyn io::Write,
    ctx: &LintContext,
    elapsed_ms: f64,
    cfg: &CliConfig,
) {
    let errors: Vec<_> = ctx
        .findings
        .iter()
        .filter(|f| f.severity == Severity::Error)
        .collect();
    let warnings: Vec<_> = ctx
        .findings
        .iter()
        .filter(|f| f.severity == Severity::Warn)
        .collect();

    if !errors.is_empty() {
        let _ = writeln!(err, "ERRORS ({}):", errors.len());
        for f in &errors {
            let _ = writeln!(
                err,
                "  [{}] {}: {} — {}",
                f.category, f.rule, f.file, f.message
            );
        }
    }

    if !cfg.quiet && !warnings.is_empty() {
        let _ = writeln!(out, "STRATEGY WARNINGS ({}):", warnings.len());
        for f in &warnings {
            let _ = writeln!(
                out,
                "  [{}] {}: {} — {}",
                f.category, f.rule, f.file, f.message
            );
        }
    }

    let _ = writeln!(
        out,
        "olga-lint: scanned {} pages in {:.1}ms | passed={} errors={} warnings={} | strategy readiness={:.1}%",
        ctx.pages.len(),
        elapsed_ms,
        ctx.total_passed(),
        errors.len(),
        warnings.len(),
        ctx.readiness_pct(),
    );
    for cat in Category::ALL {
        if !ctx.is_enabled(cat) {
            continue;
        }
        let s = ctx.stats.get(&cat).cloned().unwrap_or_default();
        let _ = writeln!(
            out,
            "  - {:<7} passed={:<4} errors={:<3} warnings={}",
            cat.as_str(),
            s.passed,
            s.errors,
            s.warnings
        );
    }
}

impl Clone for model::CategoryStats {
    fn clone(&self) -> Self {
        Self {
            passed: self.passed,
            errors: self.errors,
            warnings: self.warnings,
        }
    }
}

fn run_cli(args: &[String], out: &mut dyn io::Write, err: &mut dyn io::Write) -> i32 {
    let cfg = match parse_args(args) {
        Ok(c) => c,
        Err(msg) => {
            let _ = writeln!(err, "{msg}");
            return if msg.starts_with("USAGE:") { 0 } else { 2 };
        }
    };

    let t0 = Instant::now();
    let ctx = match linters::run_all(&cfg.root, cfg.enabled.clone()) {
        Ok(c) => c,
        Err(e) => {
            let _ = writeln!(err, "olga-lint failed: {e}");
            return 2;
        }
    };
    let elapsed_ms = t0.elapsed().as_secs_f64() * 1000.0;

    if cfg.json {
        write_json_report(out, &ctx, elapsed_ms, cfg.strict);
    } else {
        write_text_report(out, err, &ctx, elapsed_ms, &cfg);
    }

    let failed = ctx.total_errors() > 0 || (cfg.strict && ctx.total_warnings() > 0);
    if failed { 1 } else { 0 }
}

fn main() -> process::ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let code = run_cli(&args, &mut io::stdout(), &mut io::stderr());
    process::ExitCode::from(code as u8)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{TempSite, context};
    use std::fs;

    #[test]
    fn covers_json_escape_all_branches() {
        let escaped = json_escape("quote\"slash\\nl\ncr\rtab\tctrl\x07ok");
        assert_eq!(
            escaped,
            "\"quote\\\"slash\\\\nl\\ncr\\rtab\\tctrl\\u0007ok\""
        );
    }

    #[test]
    fn parses_cli_flags_and_edge_cases() {
        let args = vec![
            "--root".to_string(),
            "/srv/olga".to_string(),
            "--strict".to_string(),
            "--json".to_string(),
            "--quiet".to_string(),
            "--only".to_string(),
            "ymyl, ,seo".to_string(),
        ];
        let cfg = parse_args(&args).unwrap();
        assert!(cfg.strict);
        assert!(cfg.json);
        assert!(cfg.quiet);
        assert_eq!(cfg.enabled.len(), 2);
        assert!(cfg.enabled.contains(&Category::Ymyl));
        assert!(cfg.enabled.contains(&Category::Seo));
    }

    #[test]
    fn rejects_bad_cli_flags_and_handles_help() {
        assert!(parse_args(&["--unknown".to_string()]).is_err());
        assert!(parse_args(&["--root".to_string()]).is_err());
        assert!(parse_args(&["--only".to_string()]).is_err());
        assert!(parse_args(&["--only".to_string(), " , ".to_string()]).is_err());
        assert!(parse_args(&["--only".to_string(), "nope".to_string()]).is_err());
        let h1 = parse_args(&["-h".to_string()]).unwrap_err();
        assert!(h1.starts_with("USAGE:"));
        let h2 = parse_args(&["--help".to_string()]).unwrap_err();
        assert!(h2.starts_with("USAGE:"));
    }

    #[test]
    fn formats_valid_json_report_with_multiple_categories_and_findings() {
        let mut ctx = context(Category::Seo, Vec::new());
        ctx.enabled.insert(Category::Ymyl);
        ctx.pass(Category::Seo);
        ctx.warn(
            Category::Seo,
            "seo.test",
            "index.html",
            "Тестовое предупреждение",
        );
        ctx.error(Category::Ymyl, "ymyl.test", "index.html", "Ошибка");
        let raw = format_json_report(&ctx, 1.25, true);
        let parsed = json::parse_json(&raw).unwrap();
        assert_eq!(
            parsed
                .get("findings")
                .and_then(json::JsonValue::as_array)
                .map(|a| a.len()),
            Some(2)
        );
    }

    #[test]
    fn accessibility_cli_reports_only_broken_references_on_the_affected_page() {
        let root = TempSite::new("aria");
        fs::write(root.join("index.html"), r#"<h1 id="title">Главная</h1>"#).unwrap();
        fs::create_dir(root.join("faq")).unwrap();
        fs::write(
            root.join("faq/index.html"),
            r#"<main aria-labelledby="title">Ответы</main>"#,
        )
        .unwrap();
        let args = [
            "--root".into(),
            root.display().to_string(),
            "--only".into(),
            "a11y".into(),
            "--json".into(),
        ];
        let (mut out, mut err) = (Vec::new(), Vec::new());
        assert_eq!(
            run_cli(&args, &mut out, &mut err),
            1,
            "{}",
            String::from_utf8_lossy(&err)
        );
        let report = json::parse_json(std::str::from_utf8(&out).unwrap()).unwrap();
        let categories = report.get("categories").unwrap().as_object().unwrap();
        assert_eq!(categories.len(), 1);
        assert!(categories.contains_key("a11y"));
        let findings = report.get("findings").unwrap().as_array().unwrap();
        assert_eq!(findings.len(), 1);
        assert_eq!(
            findings[0].get("file").unwrap().as_str(),
            Some("faq/index.html")
        );
        assert_eq!(
            findings[0].get("rule").unwrap().as_str(),
            Some("a11y.missing-target")
        );
    }

    #[test]
    fn covers_run_cli_all_modes_and_exit_codes() {
        // Help exit 0
        let mut out = Vec::new();
        let mut err = Vec::new();
        assert_eq!(run_cli(&["--help".to_string()], &mut out, &mut err), 0);
        assert!(String::from_utf8_lossy(&err).contains("USAGE:"));

        // Invalid arg exit 2
        out.clear();
        err.clear();
        assert_eq!(run_cli(&["--bad-flag".to_string()], &mut out, &mut err), 2);
        assert!(String::from_utf8_lossy(&err).contains("Unknown argument"));

        // Nonexistent root exit 2
        out.clear();
        err.clear();
        let code = run_cli(
            &[
                "--root".to_string(),
                "/tmp/nonexistent_olga_lint_root_xyz".to_string(),
            ],
            &mut out,
            &mut err,
        );
        assert_eq!(code, 2);
        assert!(String::from_utf8_lossy(&err).contains("olga-lint failed:"));

        // Site with error + warning in text mode -> exit 1
        let err_site = TempSite::new("err_site");
        fs::write(
            err_site.join("index.html"),
            "<html><body><h1>A</h1><h1>B</h1></body></html>",
        )
        .unwrap();
        out.clear();
        err.clear();
        let code = run_cli(
            &[
                "--root".to_string(),
                err_site.to_string_lossy().to_string(),
                "--only".to_string(),
                "seo,ymyl".to_string(),
            ],
            &mut out,
            &mut err,
        );
        assert_eq!(code, 1);
        assert!(String::from_utf8_lossy(&err).contains("ERRORS ("));
        assert!(String::from_utf8_lossy(&out).contains("STRATEGY WARNINGS ("));

        // Site with 0 errors and >=1 warning: normal (0), --quiet (0), --strict (1), --json (0)
        let warn_site = TempSite::new("warn_site");
        // YMYL only: safe page without disclaimer => 0 errors, 1 warning (ymyl.missing-disclaimer)
        fs::write(
            warn_site.join("index.html"),
            "<html lang=\"ru\"><body><main><h1>Практика</h1><p>Спокойное дыхание.</p></main></body></html>",
        )
        .unwrap();
        let root_str = warn_site.to_string_lossy().to_string();

        out.clear();
        err.clear();
        assert_eq!(
            run_cli(
                &[
                    "--root".to_string(),
                    root_str.clone(),
                    "--only".to_string(),
                    "ymyl".to_string()
                ],
                &mut out,
                &mut err,
            ),
            0
        );
        assert!(err.is_empty());
        assert!(String::from_utf8_lossy(&out).contains("STRATEGY WARNINGS (1):"));

        out.clear();
        err.clear();
        assert_eq!(
            run_cli(
                &[
                    "--root".to_string(),
                    root_str.clone(),
                    "--only".to_string(),
                    "ymyl".to_string(),
                    "--quiet".to_string(),
                ],
                &mut out,
                &mut err,
            ),
            0
        );
        assert!(!String::from_utf8_lossy(&out).contains("STRATEGY WARNINGS"));

        out.clear();
        err.clear();
        assert_eq!(
            run_cli(
                &[
                    "--root".to_string(),
                    root_str.clone(),
                    "--only".to_string(),
                    "ymyl".to_string(),
                    "--strict".to_string(),
                ],
                &mut out,
                &mut err,
            ),
            1
        );

        out.clear();
        err.clear();
        assert_eq!(
            run_cli(
                &[
                    "--root".to_string(),
                    root_str,
                    "--only".to_string(),
                    "ymyl".to_string(),
                    "--json".to_string(),
                ],
                &mut out,
                &mut err,
            ),
            0
        );
        assert!(json::parse_json(String::from_utf8_lossy(&out).trim()).is_ok());

        // Exercise main() entrypoint directly
        let _ = super::main();
    }
}
