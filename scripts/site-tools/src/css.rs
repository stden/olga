use crate::re;
use anyhow::{Context, Result, anyhow};
use lightningcss::{
    selector::{Component, Selector},
    stylesheet::{MinifyOptions, ParserOptions, PrinterOptions, StyleSheet},
    visitor::{Visit, VisitTypes, Visitor},
};
use std::{collections::HashSet, convert::Infallible, fs, path::Path};

struct UnusedSelectors<'a> {
    used: &'a HashSet<String>,
    unused: HashSet<String>,
}

impl<'i> Visitor<'i> for UnusedSelectors<'_> {
    type Error = Infallible;

    fn visit_types(&self) -> VisitTypes {
        VisitTypes::SELECTORS
    }

    fn visit_selector(&mut self, selector: &mut Selector<'i>) -> Result<(), Infallible> {
        for part in selector.iter_raw_match_order() {
            if let Component::Class(name) | Component::ID(name) = part
                && !self.used.contains(&*name.0)
            {
                self.unused.insert(name.0.to_string());
            }
        }
        Ok(())
    }
}

fn parse_stylesheet<'a>(css: &'a str, filename: &str) -> Result<StyleSheet<'a>> {
    StyleSheet::parse(
        css,
        ParserOptions {
            filename: filename.to_owned(),
            ..Default::default()
        },
    )
    .map_err(|error| anyhow!("{error}"))
}

fn finish_minify(mut sheet: StyleSheet<'_>, unused: HashSet<String>) -> Vec<u8> {
    sheet
        .minify(MinifyOptions {
            unused_symbols: unused,
            ..Default::default()
        })
        .expect("only custom media queries can fail, and they are not enabled");
    sheet
        .to_css(PrinterOptions {
            minify: true,
            ..Default::default()
        })
        .expect("only CSS modules and URL dependencies can fail, and they are not enabled")
        .code
        .into_bytes()
}

fn minify<'a>(
    css: &str,
    pages: impl IntoIterator<Item = &'a str>,
    mut used: HashSet<String>,
) -> Result<Vec<u8>> {
    let attributes = re!(r#"\s(?:class|id)="([^"]+)""#);
    for page in pages {
        for captures in attributes.captures_iter(page) {
            used.extend(captures[1].split_whitespace().map(str::to_owned));
        }
    }
    let mut sheet = parse_stylesheet(css, "style.css")?;
    let mut selectors = UnusedSelectors {
        used: &used,
        unused: HashSet::new(),
    };
    let Ok(()) = sheet.visit(&mut selectors);
    Ok(finish_minify(sheet, selectors.unused))
}

/// Minify a standalone stylesheet without stripping dynamically added selectors.
pub fn minify_standalone(css: &str) -> Result<Vec<u8>> {
    let sheet = parse_stylesheet(css, "holiday.css")?;
    Ok(finish_minify(sheet, HashSet::new()))
}

/// Keep classes created at runtime on both pages, and include form styles only on the homepage.
pub fn build_css(root: &Path, html: &str, subpages: &[String]) -> Result<(Vec<u8>, Vec<u8>)> {
    let literals = re!(
        r#"(?:classList\.(?:add|toggle|remove)\(\s*|className\s*=\s*|\bel\(\s*['"][^'"]+['"]\s*,\s*)['"]([a-zA-Z0-9_ -]+)['"]"#
    );
    let read = |file: &str| fs::read_to_string(root.join(file)).with_context(|| file.to_owned());
    let mut dynamic = HashSet::new();
    for file in ["app.js", "tools.js", "scripts/lazy-media.js"] {
        let source = read(file)?;
        for captures in literals.captures_iter(&source) {
            dynamic.extend(captures[1].split_whitespace().map(str::to_owned));
        }
    }
    let css = read("style.css")?;
    let form = read("registration.css")?;
    let home = minify(&format!("{css}\n{form}"), [html], dynamic.clone())?;
    let detail = minify(&css, subpages.iter().map(String::as_str), dynamic)?;
    Ok((home, detail))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn runtime_selectors_survive_both_builds_but_form_styles_stay_on_the_homepage() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        fs::create_dir(root.join("scripts")).unwrap();
        fs::write(root.join("app.js"), "nav.classList.toggle('open')").unwrap();
        fs::write(root.join("tools.js"), "el('div', 'row active')").unwrap();
        fs::write(
            root.join("scripts/lazy-media.js"),
            "img.className = 'loaded'",
        )
        .unwrap();
        fs::write(
            root.join("style.css"),
            ".open{color:red}.row{display:flex}.active{color:green}.loaded{opacity:1}.home{padding:1px}.lesson{margin:1px}",
        )
        .unwrap();
        fs::write(root.join("registration.css"), ".form{color:blue}").unwrap();
        let (home, detail) = build_css(
            root,
            r#"<div class="home form">"#,
            &[r#"<div class="lesson form">"#.into()],
        )
        .unwrap();
        let home = String::from_utf8(home).unwrap();
        let detail = String::from_utf8(detail).unwrap();
        for selector in [".open", ".row", ".active", ".loaded"] {
            assert!(home.contains(selector), "{selector} missing in {home}");
            assert!(detail.contains(selector), "{selector} missing in {detail}");
        }
        assert!(home.contains(".home") && home.contains(".form") && !home.contains(".lesson"));
        assert!(
            detail.contains(".lesson") && !detail.contains(".home") && !detail.contains(".form")
        );
    }

    #[test]
    fn every_source_must_exist_and_style_css_must_be_valid_on_its_own() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        fs::create_dir(root.join("scripts")).unwrap();
        for file in [
            "app.js",
            "tools.js",
            "scripts/lazy-media.js",
            "style.css",
            "registration.css",
        ] {
            assert_eq!(build_css(root, "", &[]).unwrap_err().to_string(), file);
            fs::write(root.join(file), "").unwrap();
        }
        // Both files together form one valid rule; the detail pages load only the first.
        fs::write(root.join("style.css"), ".a,").unwrap();
        fs::write(root.join("registration.css"), ".b{color:red}").unwrap();
        let error = build_css(root, "", &[]).unwrap_err();
        assert!(error.to_string().contains("style.css"), "{error}");
    }

    #[test]
    fn keeps_only_referenced_selectors_and_runtime_classes() {
        let output = minify(
            ".gone{color:red}.live{color:red}#here{color:blue}.runtime{opacity:0}",
            [r#"<p id="here" class="live other">"#],
            HashSet::from(["runtime".to_owned()]),
        )
        .unwrap();
        let css = String::from_utf8(output).unwrap();
        assert!(!css.contains(".gone"));
        for selector in [".live", "#here", ".runtime"] {
            assert!(css.contains(selector));
        }
    }

    #[test]
    fn invalid_selector_reports_the_stylesheet_name() {
        let error = minify(". {color: red}", [""], HashSet::new()).unwrap_err();
        assert!(error.to_string().contains("style.css"), "{error}");
        let standalone = minify_standalone(".holiday-aurora{opacity:1}").unwrap();
        assert_eq!(
            String::from_utf8(standalone).unwrap(),
            ".holiday-aurora{opacity:1}"
        );
        assert!(minify_standalone(". {color:red}").is_err());
    }
}
