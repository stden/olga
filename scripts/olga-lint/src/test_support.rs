use crate::model::{Category, LintContext, PageInfo};
use std::fs;
use std::ops::Deref;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

pub fn context(category: Category, pages: Vec<PageInfo>) -> LintContext {
    LintContext {
        root_dir: std::env::temp_dir(),
        pages,
        enabled: [category].into(),
        findings: Vec::new(),
        stats: Default::default(),
        disk_files: Default::default(),
    }
}

impl LintContext {
    pub fn rule_ids(&self) -> std::collections::HashSet<&'static str> {
        self.findings.iter().map(|finding| finding.rule).collect()
    }
}

pub struct TempSite(PathBuf);

impl TempSite {
    pub fn new(tag: &str) -> Self {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let pid = std::process::id();
        let dir = std::env::temp_dir().join(format!("olga_lint_{tag}_{pid}_{nanos}"));
        fs::create_dir(&dir).expect("create temp site");
        Self(dir)
    }

    pub fn context(&self, category: Category, pages: Vec<PageInfo>) -> LintContext {
        LintContext {
            root_dir: self.0.clone(),
            ..context(category, pages)
        }
    }
}

impl Deref for TempSite {
    type Target = Path;

    fn deref(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempSite {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
