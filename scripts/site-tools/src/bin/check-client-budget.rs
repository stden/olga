use anyhow::{Context, Result, ensure};
use site_tools::{
    images::{BudgetProfile, DETAIL_CSS_LIMIT, HOME_CSS_LIMIT, verify_size},
    re, root,
};
use std::{collections::BTreeSet, fs, path::Path};

fn size(root: &Path, file: &str) -> Result<u64> {
    Ok(fs::metadata(root.join(file.trim_start_matches('/')))
        .with_context(|| file.to_string())?
        .len())
}

fn main() -> Result<()> {
    check(root())
}

fn check(root: &Path) -> Result<()> {
    let inline = re!(r"(?s)<style>(.*?)</style>");
    let sheet = re!(r#"<link rel="stylesheet" href="(/[^"?#]+)"#);
    let source = re!(r#"<script[^>]+src="(/[^"?#]+)"#);
    let mut scripts = BTreeSet::new();
    for (path, budget) in [
        ("index.html", HOME_CSS_LIMIT),
        ("lessons/index.html", DETAIL_CSS_LIMIT),
    ] {
        let html = fs::read_to_string(root.join(path))?;
        let mut bytes: u64 = inline
            .captures_iter(&html)
            .map(|cap| cap[1].len() as u64)
            .sum();
        ensure!(
            bytes != 0 || sheet.is_match(&html),
            "Missing styles for {path}"
        );
        for cap in sheet.captures_iter(&html) {
            bytes += size(root, &cap[1])?;
        }
        verify_size(&format!("{path} CSS"), bytes, budget)?;
        scripts.extend(source.captures_iter(&html).map(|cap| cap[1].to_owned()));
    }
    ensure!(!scripts.is_empty(), "Missing first-party scripts");
    let mut bytes = 0;
    for file in scripts {
        bytes += size(root, &file)?;
    }
    verify_size("First-party JavaScript", bytes, 12 * 1024)?;
    for (path, limit) in BudgetProfile::Client.images(root)? {
        verify_size(&path, size(root, &path)?, limit)?;
    }
    println!("Resource budgets passed for CSS, images and {bytes} B of first-party JavaScript.");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deployed_pages_fit_the_budgets() -> Result<()> {
        main()
    }

    #[test]
    fn incomplete_sites_cannot_pass_with_an_empty_image_budget() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let page = r#"<style>body{}</style><script src="/app.js"></script>"#;
        fs::write(root.join("app.js"), "").unwrap();
        fs::write(root.join("index.html"), page).unwrap();
        fs::create_dir(root.join("lessons")).unwrap();
        let detail = root.join("lessons/index.html");
        fs::write(&detail, [0xff]).unwrap();
        let err = check(root).unwrap_err();
        assert_eq!(
            err.downcast_ref::<std::io::Error>().unwrap().kind(),
            std::io::ErrorKind::InvalidData
        );

        fs::write(detail, page).unwrap();
        let err = check(root).unwrap_err();
        assert_eq!(
            err.downcast_ref::<std::io::Error>().unwrap().kind(),
            std::io::ErrorKind::NotFound
        );
        fs::create_dir(root.join("assets")).unwrap();
        std::os::unix::fs::symlink("missing.avif", root.join("assets/thumb-320.avif")).unwrap();
        assert_eq!(
            check(root).unwrap_err().to_string(),
            "assets/thumb-320.avif"
        );
    }

    #[test]
    fn checks_inline_styles_and_only_counts_shared_scripts_once() -> Result<()> {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        fs::create_dir(root.join("lessons")).unwrap();
        let home = root.join("index.html");
        assert!(check(root).unwrap_err().is::<std::io::Error>());
        fs::write(&home, "").unwrap();
        assert_eq!(
            check(root).unwrap_err().to_string(),
            "Missing styles for index.html"
        );
        let style = "<style>body{color:red}</style>";
        fs::write(&home, style).unwrap();
        fs::write(root.join("lessons/index.html"), style).unwrap();
        assert_eq!(
            check(root).unwrap_err().to_string(),
            "Missing first-party scripts"
        );

        let page = format!(r#"{style}<script src="/shared.js?v=1"></script>"#);
        fs::write(&home, &page).unwrap();
        fs::write(root.join("lessons/index.html"), page).unwrap();
        assert_eq!(check(root).unwrap_err().to_string(), "/shared.js");
        let script = root.join("shared.js");
        fs::write(&script, vec![0; 12 * 1024 + 1]).unwrap();
        assert!(
            check(root)
                .unwrap_err()
                .to_string()
                .contains("First-party JavaScript")
        );
        fs::write(&script, vec![0; 12 * 1024]).unwrap();
        assert!(check(root).unwrap_err().is::<std::io::Error>());
        fs::create_dir(root.join("assets")).unwrap();
        check(root).unwrap();

        let thumbnail = root.join("assets/thumb-320.avif");
        fs::write(&thumbnail, vec![0; 25_001]).unwrap();
        assert!(
            check(root)
                .unwrap_err()
                .to_string()
                .contains("thumb-320.avif")
        );

        let css = r#"<link rel="stylesheet" href="/extra.css?v=1">"#;
        fs::write(&home, format!("{style}{css}")).unwrap();
        assert_eq!(check(root).unwrap_err().to_string(), "/extra.css");
        fs::write(root.join("extra.css"), vec![0; HOME_CSS_LIMIT as usize]).unwrap();
        assert!(
            check(root)
                .unwrap_err()
                .to_string()
                .contains("index.html CSS")
        );
        Ok(())
    }
}
