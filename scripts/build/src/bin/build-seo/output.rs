//! Keep ownership of generated detail pages across successful builds.
#[path = "../../../verified/prune/policy.rs"]
mod policy;

use anyhow::{Context, Result, ensure};
use base64::{Engine, engine::general_purpose::STANDARD};
use olga_build::model::Slug;
use policy::{PruneDecision, managed_section, prune_safe};
use serde::{Deserialize, Serialize};
use site_tools::digest;
use std::{
    collections::BTreeMap,
    fs,
    io::{self, ErrorKind, Write},
    path::{Path, PathBuf},
};

const MANIFEST: &str = "data/generated-pages.json";
type Pages = BTreeMap<DetailPath, PageDigest>;

#[derive(Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(try_from = "String")]
struct DetailPath(String);

impl TryFrom<String> for DetailPath {
    type Error = anyhow::Error;

    fn try_from(path: String) -> Result<Self> {
        let (section, slug) = path
            .strip_suffix("/index.html")
            .and_then(|dir| dir.split_once('/'))
            .context("expected section/slug/index.html")?;
        ensure!(managed_section(section), "invalid section {section:?}");
        Slug::parse(slug)?;
        Ok(Self(path))
    }
}

impl DetailPath {
    fn section(&self) -> &str {
        self.0.split_once('/').expect("validated detail path").0
    }
}

#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "String")]
struct PageDigest(String);

impl PageDigest {
    fn of(bytes: impl AsRef<[u8]>) -> Self {
        Self(digest(bytes))
    }

    fn as_str(&self) -> &str {
        &self.0
    }
}

impl TryFrom<String> for PageDigest {
    type Error = anyhow::Error;

    fn try_from(text: String) -> Result<Self> {
        let mut bytes = [0; 32];
        ensure!(
            STANDARD.decode_slice(&text, &mut bytes)? == bytes.len()
                && STANDARD.encode(bytes) == text,
            "expected a canonical Base64 SHA-256 digest"
        );
        Ok(Self(text))
    }
}

#[derive(Serialize, Deserialize)]
struct Manifest {
    pages: Pages,
    checksum: PageDigest,
}

impl Manifest {
    fn checksum(pages: &Pages) -> PageDigest {
        PageDigest::of(serde_json::to_vec(pages).expect("a map of strings"))
    }

    fn encode(&self) -> Vec<u8> {
        let mut body = serde_json::to_vec_pretty(self).expect("a map of strings");
        body.push(b'\n');
        body
    }
}

fn decode(bytes: &[u8]) -> Result<Pages> {
    let saved: Manifest = serde_json::from_slice(bytes)?;
    // Verify the whole manifest before removing anything. Canonical encoding also
    // rejects duplicate keys and extra fields.
    ensure!(
        saved.checksum == Manifest::checksum(&saved.pages) && saved.encode() == bytes,
        "invalid manifest or checksum"
    );
    Ok(saved.pages)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Access {
    Read,
    Write,
}

// Check each component before descending. Reads skip links and non-regular files,
// while writes must refuse them rather than overwrite through an alias.
fn resolve(root: &Path, relative: &str, access: Access) -> Result<Option<PathBuf>> {
    ensure!(root.symlink_metadata()?.is_dir(), "invalid output root");
    let mut path = root.to_path_buf();
    let mut parts = relative.split('/').peekable();
    while let Some(part) = parts.next() {
        ensure!(
            !matches!(part, "" | "." | "..") && !part.contains(['\\', ':']),
            "invalid output path {relative:?}"
        );
        path.push(part);
        let last = parts.peek().is_none();
        match path.symlink_metadata() {
            Ok(meta) if (last && meta.is_file()) || (!last && meta.is_dir()) => {}
            Err(err) if err.kind() == ErrorKind::NotFound => {
                if access == Access::Read {
                    return Ok(None);
                }
                if !last {
                    fs::create_dir(&path)?;
                }
            }
            Err(err) => return Err(err.into()),
            Ok(_) if access == Access::Read => return Ok(None),
            Ok(_) => anyhow::bail!("unsafe output path {}", path.display()),
        }
    }
    Ok(Some(path))
}

fn write_atomic(root: &Path, relative: &str, bytes: &[u8]) -> Result<()> {
    let path = resolve(root, relative, Access::Write)?.expect("writes create missing directories");
    let temp = path.with_extension(format!("tmp.{}", std::process::id()));
    write_and_rename(&temp, &path, bytes)
}

fn write_and_rename(temp: &Path, path: &Path, bytes: &[u8]) -> Result<()> {
    let mut file = fs::File::create_new(temp)?;
    if let Err(err) = file.write_all(bytes).and_then(|_| fs::rename(temp, path)) {
        let _ = fs::remove_file(temp);
        return Err(err.into());
    }
    Ok(())
}

pub struct Output<'a> {
    root: &'a Path,
    pages: Pages,
}

impl<'a> Output<'a> {
    pub fn new(root: &'a Path) -> Self {
        Self {
            root,
            pages: Pages::new(),
        }
    }

    pub fn write(&mut self, path: &str, bytes: impl AsRef<[u8]>) -> Result<()> {
        let bytes = bytes.as_ref();
        write_atomic(self.root, path, bytes)?;
        if let Ok(path) = DetailPath::try_from(path.to_owned()) {
            self.pages.insert(path, PageDigest::of(bytes));
        }
        Ok(())
    }

    pub fn finish(self) -> Result<()> {
        if let Some(path) = resolve(self.root, MANIFEST, Access::Read)? {
            match fs::read(path)
                .map_err(Into::into)
                .and_then(|raw| decode(&raw))
            {
                Ok(previous) => self.prune(previous)?,
                Err(err) => eprintln!("Skipping pruning: {MANIFEST}: {err}"),
            }
        }
        let manifest = Manifest {
            checksum: Manifest::checksum(&self.pages),
            pages: self.pages,
        };
        write_atomic(self.root, MANIFEST, &manifest.encode())
    }

    fn prune(&self, previous: Pages) -> Result<()> {
        previous.iter().try_for_each(|(path, expected)| {
            let Some(file) = resolve(self.root, &path.0, Access::Read)? else {
                return Ok(());
            };
            let current = self.pages.get(path).map(PageDigest::as_str);
            remove_unchanged(&file, |actual| {
                prune_safe(path.section(), Some(expected.as_str()), current, actual)
            })
            .map_err(Into::into)
        })
    }
}

/// Remove a file that `decide` approves by its digest, then its directory if that is empty.
fn remove_unchanged(file: &Path, decide: impl Fn(&str) -> PruneDecision) -> io::Result<()> {
    fs::read(file).and_then(|bytes| match decide(PageDigest::of(bytes).as_str()) {
        PruneDecision::Keep | PruneDecision::KeepEdited => Ok(()),
        PruneDecision::Remove => {
            fs::remove_file(file).and_then(|()| remove_if_empty(file.parent().unwrap()))
        }
    })
}

fn remove_if_empty(path: &Path) -> io::Result<()> {
    match fs::remove_dir(path) {
        Err(err) if err.kind() != ErrorKind::DirectoryNotEmpty => Err(err),
        _ => Ok(()),
    }
}

#[cfg(test)]
#[path = "output_tests.rs"]
mod tests;
