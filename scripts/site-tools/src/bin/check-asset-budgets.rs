use anyhow::{Context, Result, ensure};
use site_tools::{
    images::{BudgetProfile, DETAIL_CSS_LIMIT, HOME_CSS_LIMIT},
    root,
};
use std::{fs, path::Path};

fn main() -> Result<()> {
    check(root())
}

fn check(root: &Path) -> Result<()> {
    let mut budgets = BudgetProfile::AllAssets.images(root)?;
    budgets.extend([
        ("app.min.js".into(), 4 * 1024),
        ("analytics.min.js".into(), 2 * 1024),
        ("home.min.css".into(), HOME_CSS_LIMIT),
        ("detail.min.css".into(), DETAIL_CSS_LIMIT),
    ]);
    let mut oversized = 0;
    for (path, limit) in &budgets {
        let size = fs::metadata(root.join(path))
            .with_context(|| path.clone())?
            .len();
        if size > *limit {
            eprintln!("{path} exceeds budget ({size} B > {limit} B)");
            oversized += 1;
        }
    }
    ensure!(oversized == 0, "{oversized} oversized assets");
    println!(
        "First-party asset size budgets passed ({} checks).",
        budgets.len()
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deployed_files_fit_the_budgets() -> Result<()> {
        main()
    }

    #[test]
    fn reports_missing_files_then_counts_all_oversized_assets() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let err = check(root).unwrap_err();
        assert_eq!(
            err.downcast_ref::<std::io::Error>().unwrap().kind(),
            std::io::ErrorKind::NotFound
        );
        fs::create_dir(root.join("assets")).unwrap();
        let err = check(root).unwrap_err();
        assert_eq!(err.to_string(), "app.min.js");
        for name in [
            "app.min.js",
            "analytics.min.js",
            "home.min.css",
            "detail.min.css",
        ] {
            fs::write(root.join(name), "").unwrap();
        }
        fs::write(root.join("assets/thumb-320.avif"), vec![0; 25_001]).unwrap();
        fs::write(root.join("app.min.js"), vec![0; 4097]).unwrap();
        assert_eq!(check(root).unwrap_err().to_string(), "2 oversized assets");
    }
}
