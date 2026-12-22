use anyhow::{Result, ensure};
use site_tools::{fingerprint, root, run_filter};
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
    let mut asset = |name: &str, code: MinifiedJs| {
        let file = format!("assets/{name}-{}.js", fingerprint(&code));
        let url = format!("/{file}");
        files.push((file, code));
        url
    };
    // The entry scripts embed the fingerprinted URLs of these files, so they come second.
    let [section_meta, lazy_media, tools] = minify_all([
        (read("scripts/section-meta")?, ScriptKind::Module),
        (read("scripts/lazy-media")?, ScriptKind::Module),
        (read("tools")?, ScriptKind::Classic),
    ])?;
    let app = read("app")?
        .replace(
            "/scripts/section-meta.js",
            &asset("section-meta", section_meta),
        )
        .replace("/scripts/lazy-media.js", &asset("lazy-media", lazy_media));
    let loader = read("scripts/tools-loader")?.replace("/tools.js", &asset("tools", tools));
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
        for file in ["app", "tools", "scripts/lazy-media", "scripts/section-meta"] {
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
        for file in [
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
        for name in ["scripts/section-meta", "scripts/lazy-media", "tools"] {
            fs::write(
                dir.path().join(format!("{name}.js")),
                format!("console.log('{name}')"),
            )
            .unwrap();
        }
        fs::write(
            dir.path().join("app.js"),
            "import('/scripts/section-meta.js'); import('/scripts/lazy-media.js')",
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
        assert_eq!(files.len(), 5);
        for (name, entry) in [
            ("section-meta", "app.min.js"),
            ("lazy-media", "app.min.js"),
            ("tools", "tools.min.js"),
        ] {
            let (path, code) = files
                .iter()
                .find(|(path, _)| path.starts_with(&format!("assets/{name}-")))
                .unwrap();
            assert!(code.0.contains(name));
            assert_eq!(path, &format!("assets/{name}-{}.js", fingerprint(code)));
            assert!(files[entry].0.contains(&format!("/{path}")));
        }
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
