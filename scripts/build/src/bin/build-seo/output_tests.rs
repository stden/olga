use super::*;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

const OLD: &str = "lessons/old/index.html";
const HTML: &str = r#"<main id="top" class="detail-section">handwritten or generated</main>"#;

#[test]
fn metadata_errors_are_distinct_from_absent_files() {
    let site = Site::new();
    assert!(
        resolve(&site.0, "missing/index.html", Access::Read)
            .unwrap()
            .is_none()
    );
    assert!(resolve(&site.0, &"a".repeat(8192), Access::Read).is_err());
    site.file("file", "existing");
    assert!(resolve(&site.0.join("file"), "child", Access::Read).is_err());
}

#[cfg(target_os = "linux")]
#[test]
fn a_directory_that_cannot_be_created_is_reported() {
    let error = resolve(Path::new("/proc"), "olga-missing/index.html", Access::Write).unwrap_err();
    assert!(error.is::<std::io::Error>(), "{error}");
}

#[test]
fn a_page_that_cannot_be_read_is_never_removed() {
    let site = Site::new();
    site.file("page/keep", "preserved");
    assert!(remove_unchanged(&site.0.join("page"), |_| PruneDecision::Remove).is_err());
    assert!(site.0.join("page/keep").is_file());
}

#[test]
fn finishing_a_build_requires_an_existing_output_root() {
    let site = Site::new();
    let root = site.0.join("missing");
    let error = Output::new(&root).finish().unwrap_err();
    assert_eq!(
        error.downcast_ref::<std::io::Error>().unwrap().kind(),
        ErrorKind::NotFound
    );
    assert!(!root.exists());
}

#[test]
fn failed_prune_preserves_the_previous_manifest_for_retry() {
    let site = Site::new();
    site.file(OLD, HTML);
    // The slug is valid, but the filesystem cannot resolve such a long component.
    // It sorts before OLD, so pruning must stop before reaching that page.
    let overlong = format!("lessons/{}/index.html", "a".repeat(8192));
    let original = manifest_with(&overlong, &digest(HTML));
    site.file(MANIFEST, &original);
    let error = Output::new(&site.0).finish().unwrap_err();
    assert!(error.is::<std::io::Error>(), "{error}");
    assert_eq!(fs::read_to_string(site.0.join(MANIFEST)).unwrap(), original);
    assert_eq!(fs::read_to_string(site.0.join(OLD)).unwrap(), HTML);
}

#[test]
fn failed_commit_removes_the_temporary_file_and_preserves_existing_directory() {
    let site = Site::new();
    site.file("dir/keep", "preserved");
    let target = site.0.join("dir");
    let tmp = site.0.join("dir.tmp");
    assert!(write_and_rename(&tmp, &target, b"new").is_err());
    assert!(!tmp.exists());
    assert_eq!(
        fs::read_to_string(target.join("keep")).unwrap(),
        "preserved"
    );
    assert!(remove_if_empty(&target.join("keep")).is_err());
}

// Assemble wire data independently of the checked manifest constructors.
fn manifest_with(path: &str, hash: &str) -> String {
    let pages = BTreeMap::from([(OLD, digest(HTML)), (path, hash.to_owned())]);
    let checksum = digest(serde_json::to_vec(&pages).unwrap());
    let document = serde_json::json!({ "pages": pages, "checksum": checksum });
    format!("{}\n", serde_json::to_string_pretty(&document).unwrap())
}

struct Site(PathBuf);

impl Site {
    fn new() -> Self {
        static ID: AtomicUsize = AtomicUsize::new(0);
        let dir = std::env::temp_dir().join(format!(
            "olga-prune-{}-{}",
            std::process::id(),
            ID.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&dir).unwrap();
        Self(dir)
    }

    fn file(&self, path: &str, body: &str) {
        let file = self.0.join(path);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, body).unwrap();
    }

    fn build(&self, pages: &[&str]) {
        let mut output = Output::new(&self.0);
        for path in pages {
            output.write(path, HTML).unwrap();
        }
        output.finish().unwrap();
    }
}

impl Drop for Site {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn typed_entries_keep_the_existing_wire_format() {
    let site = Site::new();
    let other = "courses/topic-1/index.html";
    site.build(&[OLD, other]);
    let raw = fs::read(site.0.join(MANIFEST)).unwrap();
    assert_eq!(raw, manifest_with(other, &digest(HTML)).as_bytes());
    let pages = decode(&raw).unwrap();
    let key = DetailPath::try_from(other.to_owned()).unwrap();
    assert_eq!(key.section(), "courses");
    assert_eq!(pages[&key], PageDigest::of(HTML));
}

#[test]
fn article_routes_track_details_and_keep_the_index() {
    use olga_build::model::{Page, PageKind};
    use serde_json::json;

    let path = |kind, item| {
        Page::new(kind, &item, "Статьи", "", vec![])
            .map(|page| format!("{}/index.html", page.path.dir()))
    };
    let hub = path(PageKind::Articles, json!({})).unwrap();
    let article = path(PageKind::Article, json!({"slug":"vnimanie"})).unwrap();
    assert_eq!(hub, "articles/index.html");
    assert_eq!(article, "articles/vnimanie/index.html");
    assert!(path(PageKind::Article, json!({})).is_err());
    assert!(path(PageKind::Article, json!({"slug":"../lessons"})).is_err());

    let site = Site::new();
    site.build(&[&hub, &article]);
    let pages = decode(&fs::read(site.0.join(MANIFEST)).unwrap()).unwrap();
    assert_eq!(pages.len(), 1);
    assert_eq!(pages.keys().next().unwrap().0, article);
    site.build(&[]);
    assert!(!site.0.join(article).exists());
    assert!(site.0.join(hub).is_file());
}

#[test]
fn requires_an_approved_section_a_previous_match_and_no_current_page() {
    use PruneDecision::{Keep, KeepEdited, Remove};
    for section in ["courses", "lessons", "initiations", "practices", "articles"] {
        assert_eq!(prune_safe(section, Some("same"), None, "same"), Remove);
        assert_eq!(prune_safe(section, Some("same"), Some("new"), "same"), Keep);
        assert_eq!(prune_safe(section, Some("other"), None, "same"), KeepEdited);
        assert_eq!(prune_safe(section, None, None, "same"), Keep);
    }
    for section in ["", "about", "Lessons", "lessons/", "lessons/.."] {
        assert_eq!(prune_safe(section, Some("same"), None, "same"), Keep);
    }
}

#[test]
fn prunes_only_obsolete_unchanged_generated_details() {
    let site = Site::new();
    let keep = "courses/keep/index.html";
    let edited = "practices/edited/index.html";
    let extra = "initiations/one/index.html";
    let handmade = "lessons/handwritten/index.html";
    site.build(&[
        OLD,
        keep,
        edited,
        extra,
        "about/index.html",
        "lessons/index.html",
    ]);
    site.file(edited, "local edits");
    site.file(handmade, HTML);
    site.file("initiations/one/notes.txt", "keep");
    site.build(&[keep]);
    assert!(!site.0.join("lessons/old").exists());
    assert!(!site.0.join(extra).exists());
    for path in [keep, handmade, "about/index.html", "lessons/index.html"] {
        assert_eq!(fs::read_to_string(site.0.join(path)).unwrap(), HTML);
    }
    assert_eq!(
        fs::read_to_string(site.0.join(edited)).unwrap(),
        "local edits"
    );
    assert!(site.0.join("initiations/one/notes.txt").is_file());

    // Neither a subsequent build nor recreating an old path restores ownership.
    let manifest = fs::read(site.0.join(MANIFEST)).unwrap();
    site.file(OLD, HTML);
    site.build(&[keep]);
    assert_eq!(fs::read(site.0.join(MANIFEST)).unwrap(), manifest);
    assert!(site.0.join(OLD).is_file());
}

#[test]
fn missing_corrupt_and_tampered_manifests_do_not_authorize_deletions() {
    for damage in ["missing", "malformed", "tampered"] {
        let site = Site::new();
        site.build(&[OLD, "courses/topic/index.html"]);
        let path = site.0.join(MANIFEST);
        match damage {
            "missing" => fs::remove_file(&path).unwrap(),
            "malformed" => fs::write(&path, "{").unwrap(),
            _ => {
                let raw = fs::read_to_string(&path).unwrap();
                fs::write(&path, raw.replace("courses/topic", "courses/other")).unwrap();
            }
        }
        site.build(&[]);
        assert!(site.0.join(OLD).is_file(), "{damage}");
        assert!(site.0.join("courses/topic/index.html").is_file());
        assert!(decode(&fs::read(path).unwrap()).unwrap().is_empty());
    }
}

#[test]
fn even_a_checksummed_invalid_entry_disables_the_whole_prune() {
    let site = Site::new();
    site.file(OLD, HTML);
    site.file("about/index.html", HTML);
    for path in [
        "about/index.html",
        "lessons/index.html",
        "lessons/../../outside/index.html",
        "lessons/../about/index.html",
        "lessons/./index.html",
        "lessons//index.html",
        "lessons/%2e%2e/index.html",
        "lessons/old/index.html/extra",
        "lessons/old/notes.txt",
        "practices/invalid_slug/index.html",
        "practices/nested/path/index.html",
        "/lessons/old/index.html",
        r"lessons\old\index.html",
    ] {
        let manifest = manifest_with(path, &digest(HTML));
        assert!(
            serde_json::from_str::<Manifest>(&manifest).is_err(),
            "{path}"
        );
        assert!(decode(manifest.as_bytes()).is_err(), "{path}");
        site.file(MANIFEST, &manifest);
        site.build(&[]);
        assert!(site.0.join(OLD).is_file(), "{path}");
        assert!(site.0.join("about/index.html").is_file(), "{path}");
    }
}

#[test]
fn malformed_digests_disable_pruning_even_with_a_valid_checksum() {
    let site = Site::new();
    site.file(OLD, HTML);
    for hash in [
        format!("{}=", "!".repeat(43)),
        format!("{}==", "A".repeat(42)), // 31 bytes
        format!("{}B=", "A".repeat(42)), // nonzero unused bits
        "A".repeat(44),                  // 33 bytes
        "A".repeat(43),                  // missing padding
    ] {
        let raw = manifest_with("courses/other/index.html", &hash);
        assert!(serde_json::from_str::<Manifest>(&raw).is_err(), "{hash}");
        assert!(decode(raw.as_bytes()).is_err(), "{hash}");
        site.file(MANIFEST, &raw);
        site.build(&[]);
        assert!(site.0.join(OLD).is_file(), "{hash}");
    }
}

#[cfg(unix)]
#[test]
fn symlinks_in_any_path_component_do_not_grant_access() {
    use std::os::unix::fs::symlink;
    for path in ["lessons", "lessons/old", OLD, "data", MANIFEST] {
        let site = Site::new();
        let outside = Site::new();
        site.build(&[OLD]);
        let link = site.0.join(path);
        let target = outside.0.join("target");
        fs::rename(&link, &target).unwrap();
        symlink(&target, &link).unwrap();
        let mut output = Output::new(&site.0);
        if path.starts_with("lessons") {
            assert!(output.write(OLD, "replacement").is_err());
            output.finish().unwrap();
        } else {
            assert!(output.finish().is_err());
        }
        assert!(link.is_symlink(), "{path}");
        assert_eq!(
            fs::read_to_string(site.0.join(OLD)).unwrap(),
            HTML,
            "{path}"
        );
    }
}

#[cfg(unix)]
#[test]
fn output_writes_refuse_traversal_and_preexisting_temporary_symlinks() {
    let site = Site::new();
    site.file(OLD, HTML);
    let mut output = Output::new(&site.0);
    for path in ["lessons/../notes", "/outside", "lessons/old/../../notes"] {
        assert!(output.write(path, "replacement").is_err());
    }
    let temp = site
        .0
        .join(OLD)
        .with_extension(format!("tmp.{}", std::process::id()));
    std::os::unix::fs::symlink(site.0.join(OLD), &temp).unwrap();
    assert!(output.write(OLD, "replacement").is_err());
    assert_eq!(fs::read_to_string(site.0.join(OLD)).unwrap(), HTML);
    assert!(temp.is_symlink());
    assert!(!site.0.join("notes").exists());
}
