use std::collections::{BTreeMap, HashMap, HashSet};
use std::fmt;

use crate::json::JsonValue;

pub const PUBLIC_URL: &str = "http://osancara.com";
pub const MCP_URL: &str = "https://olga.hara.center/mcp";

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Severity {
    Error,
    Warn,
}

impl Severity {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Error => "error",
            Self::Warn => "warn",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Category {
    Ymyl,
    Seo,
    Schema,
    Geo,
    Eeat,
    Content,
    Media,
    A11y,
}

impl Category {
    pub const ALL: [Self; 8] = [
        Self::Ymyl,
        Self::Seo,
        Self::Schema,
        Self::Geo,
        Self::Eeat,
        Self::Content,
        Self::Media,
        Self::A11y,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Ymyl => "ymyl",
            Self::Seo => "seo",
            Self::Schema => "schema",
            Self::Geo => "geo",
            Self::Eeat => "eeat",
            Self::Content => "content",
            Self::Media => "media",
            Self::A11y => "a11y",
        }
    }

    pub fn from_name(name: &str) -> Option<Self> {
        match name.trim().to_ascii_lowercase().as_str() {
            "ymyl" => Some(Self::Ymyl),
            "seo" => Some(Self::Seo),
            "schema" => Some(Self::Schema),
            "geo" => Some(Self::Geo),
            "eeat" | "e-e-a-t" => Some(Self::Eeat),
            "content" => Some(Self::Content),
            "media" => Some(Self::Media),
            "a11y" => Some(Self::A11y),
            _ => None,
        }
    }
}

impl fmt::Display for Category {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Finding {
    pub severity: Severity,
    pub category: Category,
    pub rule: &'static str,
    pub file: String,
    pub message: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PageKind {
    Home,
    CourseDetail,
    CoursesHub,
    ArticleDetail,
    ArticlesHub,
    LessonDetail,
    LessonsHub,
    InitiationDetail,
    InitiationsHub,
    PracticeDetail,
    PracticesHub,
    About,
    Faq,
    Contact,
    Start,
    Other,
}

impl PageKind {
    pub fn from_rel_path(rel_path: &str) -> Self {
        match rel_path {
            "index.html" => Self::Home,
            "start/index.html" => Self::Start,
            "courses/index.html" => Self::CoursesHub,
            "articles/index.html" => Self::ArticlesHub,
            "lessons/index.html" => Self::LessonsHub,
            "initiations/index.html" => Self::InitiationsHub,
            "practices/index.html" => Self::PracticesHub,
            "about/index.html" => Self::About,
            "faq/index.html" => Self::Faq,
            "contact/index.html" => Self::Contact,
            p if p.starts_with("courses/") && p.ends_with("/index.html") => Self::CourseDetail,
            p if p.starts_with("articles/") && p.ends_with("/index.html") => Self::ArticleDetail,
            p if p.starts_with("lessons/") && p.ends_with("/index.html") => Self::LessonDetail,
            p if p.starts_with("initiations/") && p.ends_with("/index.html") => {
                Self::InitiationDetail
            }
            p if p.starts_with("practices/") && p.ends_with("/index.html") => Self::PracticeDetail,
            _ => Self::Other,
        }
    }

    pub fn expected_canonical_url(self, rel_path: &str) -> String {
        if rel_path == "index.html" {
            return format!("{PUBLIC_URL}/");
        }
        if let Some(dir) = rel_path.strip_suffix("index.html") {
            let trimmed = dir.trim_matches('/');
            return format!("{PUBLIC_URL}/{trimmed}/");
        }
        format!("{PUBLIC_URL}/{}", rel_path.trim_start_matches('/'))
    }
}

#[derive(Debug, Clone, Default)]
pub struct ImgTag {
    pub src: String,
    pub srcset: String,
    pub width: String,
    pub height: String,
    pub alt: Option<String>,
    pub loading: String,
    pub snippet: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MediaKind {
    Audio,
    Video,
    Iframe,
}

impl MediaKind {
    pub fn from_tag_name(name: &str) -> Option<Self> {
        match name {
            "audio" => Some(Self::Audio),
            "video" => Some(Self::Video),
            "iframe" => Some(Self::Iframe),
            _ => None,
        }
    }

    pub fn tag_name(self) -> &'static str {
        match self {
            Self::Audio => "audio",
            Self::Video => "video",
            Self::Iframe => "iframe",
        }
    }
}

#[derive(Debug, Clone)]
pub struct MediaEmbedTag {
    pub kind: MediaKind,
    pub preload: String,
    pub loading: String,
    pub src: String,
}

#[derive(Debug, Clone, Default)]
pub struct LinkTag {
    pub rel: String,
    pub href: String,
    pub imagesrcset: String,
}

#[derive(Debug, Clone, Default)]
pub struct AnchorTag {
    pub href: String,
}

#[derive(Debug, Clone, Default)]
pub struct MetaTag {
    pub name: String,
    pub property: String,
    pub content: String,
}

#[derive(Debug, Clone, Default)]
pub struct ParsedHtml {
    pub html_lang: String,
    pub title: String,
    pub metas: Vec<MetaTag>,
    pub links: Vec<LinkTag>,
    pub json_ld_blocks: Vec<String>,
    pub body_without_style_script: String,
    pub has_inline_style_attr: bool,
    pub has_inline_event_attr: bool,
    pub h1s: Vec<String>,
    pub headings_lower: Vec<String>,
    pub ids: HashMap<String, usize>,
    pub id_references: Vec<(String, String)>,
    pub labelable_ids: HashSet<String>,
    pub anchors: Vec<AnchorTag>,
    pub imgs: Vec<ImgTag>,
    pub source_srcsets: Vec<String>,
    pub media_embeds: Vec<MediaEmbedTag>,
    pub main_text: String,
    pub main_lower: String,
    pub full_text_lower: String,
    pub main_word_count: usize,
    pub has_ul_bullets: bool,
}

impl ParsedHtml {
    pub fn meta_name(&self, target: &str) -> Option<&str> {
        self.metas
            .iter()
            .find(|m| m.name.eq_ignore_ascii_case(target))
            .map(|m| m.content.as_str())
    }

    pub fn meta_property(&self, target: &str) -> Option<&str> {
        self.metas
            .iter()
            .find(|m| m.property.eq_ignore_ascii_case(target))
            .map(|m| m.content.as_str())
    }

    pub fn link_href(&self, rel_target: &str) -> Option<&str> {
        self.links
            .iter()
            .find(|l| {
                l.rel
                    .split_whitespace()
                    .any(|token| token.eq_ignore_ascii_case(rel_target))
            })
            .map(|l| l.href.as_str())
    }
}

#[derive(Debug)]
pub struct PageInfo {
    pub rel_path: String,
    pub canonical_expected: String,
    pub kind: PageKind,
    pub html: String,
    pub doc: ParsedHtml,
    pub parsed_json_ld: Vec<Result<JsonValue, String>>,
}

#[derive(Debug, Default)]
pub struct CategoryStats {
    pub passed: usize,
    pub errors: usize,
    pub warnings: usize,
}

#[derive(Debug)]
pub struct LintContext {
    pub root_dir: std::path::PathBuf,
    pub pages: Vec<PageInfo>,
    pub enabled: HashSet<Category>,
    pub findings: Vec<Finding>,
    pub stats: BTreeMap<Category, CategoryStats>,
    pub disk_files: HashSet<String>,
}

impl LintContext {
    pub fn is_enabled(&self, cat: Category) -> bool {
        self.enabled.contains(&cat)
    }

    pub fn pass(&mut self, cat: Category) {
        if !self.is_enabled(cat) {
            return;
        }
        self.stats.entry(cat).or_default().passed += 1;
    }

    pub fn error(
        &mut self,
        cat: Category,
        rule: &'static str,
        file: impl Into<String>,
        message: impl Into<String>,
    ) {
        self.record(Severity::Error, cat, rule, file, message);
    }

    pub fn warn(
        &mut self,
        cat: Category,
        rule: &'static str,
        file: impl Into<String>,
        message: impl Into<String>,
    ) {
        self.record(Severity::Warn, cat, rule, file, message);
    }

    fn record(
        &mut self,
        severity: Severity,
        category: Category,
        rule: &'static str,
        file: impl Into<String>,
        message: impl Into<String>,
    ) {
        if !self.is_enabled(category) {
            return;
        }
        let stats = self.stats.entry(category).or_default();
        match severity {
            Severity::Error => stats.errors += 1,
            Severity::Warn => stats.warnings += 1,
        }
        self.findings.push(Finding {
            severity,
            category,
            rule,
            file: file.into(),
            message: message.into(),
        });
    }

    pub fn total_errors(&self) -> usize {
        self.stats.values().map(|s| s.errors).sum()
    }

    pub fn total_warnings(&self) -> usize {
        self.stats.values().map(|s| s.warnings).sum()
    }

    pub fn total_passed(&self) -> usize {
        self.stats.values().map(|s| s.passed).sum()
    }

    pub fn readiness_pct(&self) -> f64 {
        let passed = self.total_passed();
        let failed = self.total_errors() + self.total_warnings();
        let total = passed + failed;
        if total == 0 {
            100.0
        } else {
            (passed as f64 / total as f64) * 100.0
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::context;

    #[test]
    fn covers_severity_and_category_conversions() {
        assert_eq!(Severity::Error.as_str(), "error");
        assert_eq!(Severity::Warn.as_str(), "warn");

        let expected = [
            (Category::Ymyl, "ymyl", "YMYL"),
            (Category::Seo, "seo", " seo "),
            (Category::Schema, "schema", "Schema"),
            (Category::Geo, "geo", "GEO"),
            (Category::Eeat, "eeat", "eeat"),
            (Category::Content, "content", "content"),
            (Category::Media, "media", "media"),
            (Category::A11y, "a11y", "A11Y"),
        ];
        assert_eq!(Category::ALL.len(), expected.len());
        for (cat, slug, input) in expected {
            assert_eq!(cat.as_str(), slug);
            assert_eq!(format!("{cat}"), slug);
            assert_eq!(Category::from_name(input), Some(cat));
        }
        assert_eq!(Category::from_name("E-E-A-T"), Some(Category::Eeat));
        assert_eq!(Category::from_name("unknown"), None);
    }

    #[test]
    fn covers_page_kind_and_canonical_urls() {
        let cases = [
            ("index.html", PageKind::Home, "http://osancara.com/"),
            (
                "start/index.html",
                PageKind::Start,
                "http://osancara.com/start/",
            ),
            (
                "courses/index.html",
                PageKind::CoursesHub,
                "http://osancara.com/courses/",
            ),
            (
                "articles/index.html",
                PageKind::ArticlesHub,
                "http://osancara.com/articles/",
            ),
            (
                "lessons/index.html",
                PageKind::LessonsHub,
                "http://osancara.com/lessons/",
            ),
            (
                "initiations/index.html",
                PageKind::InitiationsHub,
                "http://osancara.com/initiations/",
            ),
            (
                "practices/index.html",
                PageKind::PracticesHub,
                "http://osancara.com/practices/",
            ),
            (
                "about/index.html",
                PageKind::About,
                "http://osancara.com/about/",
            ),
            ("faq/index.html", PageKind::Faq, "http://osancara.com/faq/"),
            (
                "contact/index.html",
                PageKind::Contact,
                "http://osancara.com/contact/",
            ),
            (
                "courses/body/index.html",
                PageKind::CourseDetail,
                "http://osancara.com/courses/body/",
            ),
            (
                "articles/topic/index.html",
                PageKind::ArticleDetail,
                "http://osancara.com/articles/topic/",
            ),
            (
                "lessons/breath/index.html",
                PageKind::LessonDetail,
                "http://osancara.com/lessons/breath/",
            ),
            (
                "initiations/light/index.html",
                PageKind::InitiationDetail,
                "http://osancara.com/initiations/light/",
            ),
            (
                "practices/balance/index.html",
                PageKind::PracticeDetail,
                "http://osancara.com/practices/balance/",
            ),
            (
                "courses/raw.html",
                PageKind::Other,
                "http://osancara.com/courses/raw.html",
            ),
            (
                "articles/raw.html",
                PageKind::Other,
                "http://osancara.com/articles/raw.html",
            ),
            (
                "lessons/raw.html",
                PageKind::Other,
                "http://osancara.com/lessons/raw.html",
            ),
            (
                "initiations/raw.html",
                PageKind::Other,
                "http://osancara.com/initiations/raw.html",
            ),
            (
                "practices/raw.html",
                PageKind::Other,
                "http://osancara.com/practices/raw.html",
            ),
            ("/404.html", PageKind::Other, "http://osancara.com/404.html"),
        ];
        for (rel, expected_kind, expected_url) in cases {
            let kind = PageKind::from_rel_path(rel);
            assert_eq!(kind, expected_kind);
            assert_eq!(kind.expected_canonical_url(rel), expected_url);
        }
    }

    #[test]
    fn covers_parsed_html_lookups_and_lint_context() {
        let doc = ParsedHtml {
            metas: vec![
                MetaTag {
                    name: "Description".to_string(),
                    property: String::new(),
                    content: "desc".to_string(),
                },
                MetaTag {
                    name: String::new(),
                    property: "OG:Title".to_string(),
                    content: "title".to_string(),
                },
            ],
            links: vec![LinkTag {
                rel: "noopener Canonical".to_string(),
                href: "http://osancara.com/".to_string(),
                imagesrcset: String::new(),
            }],
            ..ParsedHtml::default()
        };
        assert_eq!(doc.meta_name("description"), Some("desc"));
        assert_eq!(doc.meta_name("missing"), None);
        assert_eq!(doc.meta_property("og:title"), Some("title"));
        assert_eq!(doc.meta_property("missing"), None);
        assert_eq!(doc.link_href("canonical"), Some("http://osancara.com/"));
        assert_eq!(doc.link_href("preload"), None);
        assert_eq!(MediaKind::from_tag_name("audio"), Some(MediaKind::Audio));
        assert_eq!(MediaKind::from_tag_name("video"), Some(MediaKind::Video));
        assert_eq!(MediaKind::from_tag_name("iframe"), Some(MediaKind::Iframe));
        assert_eq!(MediaKind::from_tag_name("div"), None);
        assert_eq!(MediaKind::Audio.tag_name(), "audio");
        assert_eq!(MediaKind::Video.tag_name(), "video");
        assert_eq!(MediaKind::Iframe.tag_name(), "iframe");

        let mut ctx = context(Category::Seo, Vec::new());
        assert_eq!(ctx.readiness_pct(), 100.0);

        // Disabled category calls should be ignored
        ctx.pass(Category::Media);
        ctx.error(Category::Media, "media.test", "index.html", "ignored");
        ctx.warn(Category::Media, "media.test", "index.html", "ignored");
        assert_eq!(ctx.total_passed(), 0);
        assert_eq!(ctx.total_errors(), 0);
        assert_eq!(ctx.total_warnings(), 0);
        assert!(ctx.findings.is_empty());

        // Enabled category calls should accumulate
        ctx.pass(Category::Seo);
        ctx.pass(Category::Seo);
        ctx.error(Category::Seo, "seo.err", "index.html", "err");
        assert_eq!(ctx.total_errors(), 1);
        assert_eq!(ctx.total_warnings(), 0);
        ctx.warn(Category::Seo, "seo.warn", "index.html", "warn");
        assert_eq!(ctx.total_passed(), 2);
        assert_eq!(ctx.total_errors(), 1);
        assert_eq!(ctx.total_warnings(), 1);
        assert_eq!(ctx.findings.len(), 2);
        assert_eq!(ctx.findings[0].severity, Severity::Error);
        assert_eq!(ctx.findings[1].severity, Severity::Warn);
        assert!((ctx.readiness_pct() - 50.0).abs() < 1e-6);
    }
}
