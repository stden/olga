pub mod catalog;

use base64::{Engine, engine::general_purpose::STANDARD};
use sha2::{Digest, Sha256};
use std::{fs, io, path::Path};

pub fn root() -> &'static Path {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .parent()
        .unwrap()
}

/// All entries of a directory, or the first error met while listing it.
pub fn entries(dir: &Path) -> io::Result<Vec<fs::DirEntry>> {
    fs::read_dir(dir)?.collect()
}

pub fn digest(content: impl AsRef<[u8]>) -> String {
    STANDARD.encode(Sha256::digest(content))
}

pub fn fingerprint(content: impl AsRef<[u8]>) -> String {
    // Six bytes give twelve hexadecimal digits.
    Sha256::digest(content)[..6]
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

mod css;
pub use css::{build_css, minify_standalone};
pub mod images;

/// Compile each literal once, including patterns used on every page of the catalog.
#[macro_export]
macro_rules! re {
    ($pattern:literal) => {{
        static PATTERN: std::sync::LazyLock<regex::Regex> =
            std::sync::LazyLock::new(|| regex::Regex::new($pattern).unwrap());
        &*PATTERN
    }};
}

/// Send large documents to Node library bindings and command-line filters on stdin.
pub fn run_filter(
    root: &Path,
    program: impl AsRef<std::ffi::OsStr>,
    args: &[&str],
    input: &[u8],
) -> anyhow::Result<Vec<u8>> {
    use anyhow::{Context, ensure};
    use std::{
        io::Write,
        process::{Command, Stdio},
    };
    let program = program.as_ref();
    let mut child = Command::new(program)
        .current_dir(root)
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .with_context(|| format!("starting {program:?}"))?;
    let write = child.stdin.take().unwrap().write_all(input);
    let output = child.wait_with_output().expect("own child process");
    ensure!(
        output.status.success(),
        "{program:?} exited with {}",
        output.status
    );
    write?;
    Ok(output.stdout)
}
