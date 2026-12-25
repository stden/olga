use anyhow::{Result, ensure};
use site_tools::{fingerprint, minify_standalone, root, run_filter};
use std::{collections::HashMap, fs, path::Path, thread};

enum ScriptKind {
    Classic,
    Module,
}

/// Nonempty Terser output ready to fingerprint and write.
pub struct MinifiedJs(String);

impl AsRef<[u8]> for MinifiedJs {
    fn as_ref(&self) -> &[u8] {
        self.0.as_bytes()
    }
}

pub struct Scripts {
    pub files: Vec<(String, MinifiedJs)>,
    pub app: String,
    pub tools: String,
}

fn minify(source: &str, kind: ScriptKind) -> Result<MinifiedJs> {
    let mut args = vec!["--compress", "--mangle", "--format", "comments=false"];
    match kind {
        ScriptKind::Classic => {}
        ScriptKind::Module => args.push("--module"),
    }
    let bytes = run_filter(
        root(),
        root().join("node_modules/.bin/terser"),
        &args,
        source.as_bytes(),
    )?;
    let code = String::from_utf8(bytes)
        .expect("Terser writes UTF-8")
        .trim_end()
        .to_owned();
    ensure!(!code.is_empty(), "terser returned empty output");
    Ok(MinifiedJs(code))
}

/// Run one Terser process per script, all at the same time.
fn minify_all<const N: usize>(sources: [(String, ScriptKind); N]) -> Result<[MinifiedJs; N]> {
    let results = thread::scope(|scope| {
        sources
            .map(|(source, kind)| scope.spawn(move || minify(&source, kind)))
            .map(|job| job.join().expect("minifier panicked"))
    });
    let codes = results.into_iter().collect::<Result<Vec<_>>>()?;
    Ok(codes.try_into().ok().expect("one output per source"))
}

pub fn scripts(client: &HashMap<String, String>) -> Result<Scripts> {
    scripts_from(root(), client)
}

fn scripts_from(dir: &Path, client: &HashMap<String, String>) -> Result<Scripts> {
    let mut files = vec![];
    let read = |name: &str| {
        let file = format!("{name}.js");
        match client.get(&file) {
            Some(source) => Ok(source.clone()),
            None => fs::read_to_string(dir.join(file)),
        }
    };
    let mut asset = |name: &str, ext: &str, code: MinifiedJs| {
        let file = format!("assets/{name}-{}.{ext}", fingerprint(&code));
        let url = format!("/{file}");
        files.push((file, code));
        url
    };
    let holiday_css_raw = fs::read_to_string(dir.join("scripts/holiday.css"))?;
    let holiday_css_min =
        String::from_utf8(minify_standalone(&holiday_css_raw)?).expect("CSS minifier writes UTF-8");
    ensure!(
        !holiday_css_min.is_empty(),
        "css minifier returned empty output"
    );
    let holiday_css = asset("holiday", "css", MinifiedJs(holiday_css_min));
    let holiday_source = read("scripts/holiday")?.replace("/scripts/holiday.css", &holiday_css);
    // The entry scripts embed the fingerprinted URLs of these files, so they come second.
    let [section_meta, lazy_media, tools, holiday] = minify_all([
        (read("scripts/section-meta")?, ScriptKind::Module),
        (read("scripts/lazy-media")?, ScriptKind::Module),
        (read("tools")?, ScriptKind::Classic),
        (holiday_source, ScriptKind::Module),
    ])?;
    let app = read("app")?
        .replace(
            "/scripts/section-meta.js",
            &asset("section-meta", "js", section_meta),
        )
        .replace(
            "/scripts/lazy-media.js",
            &asset("lazy-media", "js", lazy_media),
        )
        .replace("./scripts/holiday.js", &asset("holiday", "js", holiday));
    let loader = read("scripts/tools-loader")?.replace("/tools.js", &asset("tools", "js", tools));
    let [bundle, loader] = minify_all([(app, ScriptKind::Classic), (loader, ScriptKind::Module)])?;
    let app = format!("/app.min.js?v={}", fingerprint(&bundle));
    let tools = format!("/tools.min.js?v={}", &fingerprint(&loader)[..10]);
    files.push(("app.min.js".into(), bundle));
    files.push(("tools.min.js".into(), loader));
    Ok(Scripts { files, app, tools })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_empty_output_including_a_loader_optimized_away() {
        let dir = tempfile::tempdir().unwrap();
        fs::create_dir(dir.path().join("scripts")).unwrap();
        fs::write(dir.path().join("scripts/holiday.css"), ".a{opacity:1}").unwrap();
        for file in [
            "app",
            "tools",
            "scripts/holiday",
            "scripts/lazy-media",
            "scripts/section-meta",
        ] {
            fs::write(dir.path().join(format!("{file}.js")), "console.log(1)").unwrap();
        }
        let loader = dir.path().join("scripts/tools-loader.js");
        fs::write(&loader, "const unused = 1;").unwrap();
        let error = scripts_from(dir.path(), &HashMap::new()).err().unwrap();
        assert_eq!(error.to_string(), "terser returned empty output");
        fs::write(loader, "import('/tools.js')").unwrap();
        let scripts = scripts_from(dir.path(), &HashMap::new()).unwrap();
        let files = scripts
            .files
            .into_iter()
            .collect::<std::collections::HashMap<_, _>>();
        let target = files
            .keys()
            .find(|f| f.starts_with("assets/tools-"))
            .unwrap();
        assert!(files["tools.min.js"].0.contains(target));
        let module = dir.path().join("scripts/lazy-media.js");
        fs::write(module, "const unused = 1;").unwrap();
        assert!(scripts_from(dir.path(), &HashMap::new()).is_err());
    }

    #[test]
    fn missing_sources_and_invalid_dependency_syntax_stop_the_build() {
        let dir = tempfile::tempdir().unwrap();
        fs::create_dir(dir.path().join("scripts")).unwrap();
        assert_eq!(
            scripts_from(dir.path(), &HashMap::new())
                .err()
                .unwrap()
                .downcast_ref::<std::io::Error>()
                .unwrap()
                .kind(),
            std::io::ErrorKind::NotFound
        );
        fs::write(dir.path().join("scripts/holiday.css"), ". {color:red}").unwrap();
        assert!(scripts_from(dir.path(), &HashMap::new()).is_err());
        fs::write(dir.path().join("scripts/holiday.css"), "").unwrap();
        assert_eq!(
            scripts_from(dir.path(), &HashMap::new())
                .err()
                .unwrap()
                .to_string(),
            "css minifier returned empty output"
        );
        fs::write(dir.path().join("scripts/holiday.css"), ".h{opacity:1}").unwrap();
        for file in [
            "scripts/holiday",
            "scripts/section-meta",
            "scripts/lazy-media",
            "tools",
            "app",
            "scripts/tools-loader",
        ] {
            let err = scripts_from(dir.path(), &HashMap::new()).err().unwrap();
            assert_eq!(
                err.downcast_ref::<std::io::Error>().unwrap().kind(),
                std::io::ErrorKind::NotFound,
                "missing {file}.js"
            );
            fs::write(dir.path().join(format!("{file}.js")), "console.log(1)").unwrap();
        }
        fs::write(dir.path().join("scripts/lazy-media.js"), "export const = ;").unwrap();
        let err = scripts_from(dir.path(), &HashMap::new())
            .err()
            .unwrap()
            .to_string();
        assert!(err.contains("terser") && err.contains("exited"), "{err}");
    }

    #[test]
    fn entry_points_reference_the_fingerprinted_output_of_each_dependency() {
        let dir = tempfile::tempdir().unwrap();
        fs::create_dir(dir.path().join("scripts")).unwrap();
        fs::write(
            dir.path().join("scripts/holiday.css"),
            ".holiday{opacity:1}",
        )
        .unwrap();
        fs::write(
            dir.path().join("scripts/holiday.js"),
            "export const css = '/scripts/holiday.css'; console.log(css);",
        )
        .unwrap();
        for name in ["scripts/section-meta", "scripts/lazy-media", "tools"] {
            fs::write(
                dir.path().join(format!("{name}.js")),
                format!("console.log('{name}')"),
            )
            .unwrap();
        }
        fs::write(
            dir.path().join("app.js"),
            "import('./scripts/holiday.js'); import('/scripts/section-meta.js'); import('/scripts/lazy-media.js')",
        )
        .unwrap();
        fs::write(
            dir.path().join("scripts/tools-loader.js"),
            "import('/tools.js')",
        )
        .unwrap();
        let scripts = scripts_from(dir.path(), &HashMap::new()).unwrap();
        let files = scripts
            .files
            .into_iter()
            .collect::<std::collections::HashMap<_, _>>();
        assert_eq!(files.len(), 7);
        for (name, entry) in [
            ("section-meta", "app.min.js"),
            ("lazy-media", "app.min.js"),
            ("holiday", "app.min.js"),
            ("tools", "tools.min.js"),
        ] {
            let (path, code) = files
                .iter()
                .find(|(path, _)| {
                    path.starts_with(&format!("assets/{name}-")) && path.ends_with(".js")
                })
                .unwrap();
            assert_eq!(path, &format!("assets/{name}-{}.js", fingerprint(code)));
            assert!(files[entry].0.contains(&format!("/{path}")));
        }
        let (css_path, css_code) = files
            .iter()
            .find(|(path, _)| path.starts_with("assets/holiday-") && path.ends_with(".css"))
            .unwrap();
        assert_eq!(
            css_path,
            &format!("assets/holiday-{}.css", fingerprint(css_code))
        );
        let (_, holiday_js_code) = files
            .iter()
            .find(|(path, _)| path.starts_with("assets/holiday-") && path.ends_with(".js"))
            .unwrap();
        assert!(holiday_js_code.0.contains(&format!("/{css_path}")));
        assert_eq!(
            scripts.app,
            format!("/app.min.js?v={}", fingerprint(&files["app.min.js"]))
        );
        assert_eq!(
            scripts.tools,
            format!(
                "/tools.min.js?v={}",
                &fingerprint(&files["tools.min.js"])[..10]
            )
        );
    }

    #[test]
    fn only_modules_can_drop_unused_global_functions() {
        let source = "function globalEntry() {} console.log(1)";
        let classic = minify(source, ScriptKind::Classic).unwrap();
        let module = minify(source, ScriptKind::Module).unwrap();
        assert!(classic.0.contains("globalEntry"));
        assert!(!module.0.contains("globalEntry"));
    }
}
