//! Run each package in its own directory so Cargo finds its manifest and configuration.
use crate::run;
use anyhow::{Context, Result, ensure};
use serde_json::Value;
use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::{fs, io};

#[derive(Clone, Copy, Debug)]
pub enum Task {
    Check,
    Format,
    Test,
    Coverage,
}

fn entries(dir: &Path) -> io::Result<Vec<PathBuf>> {
    fs::read_dir(dir)?
        .map(|entry| entry.map(|entry| entry.path()))
        .collect()
}

fn crates(root: &Path) -> Result<Vec<PathBuf>> {
    let mut packages = Vec::new();
    for path in entries(&root.join("scripts"))? {
        if path.join("Cargo.toml").is_file() {
            packages.push(path);
        }
    }
    ensure!(!packages.is_empty(), "no Rust crates under scripts/");
    packages.sort();
    Ok(packages)
}

/// Regions that no test executed, as `file:line:column`.
///
/// Unit tests and command-line tests run separately compiled copies of the same source.
/// The LLVM summary counts only the better copy; here a region needs a hit in any of them.
fn missed_regions(report: &Value) -> Vec<String> {
    const CODE: u64 = 0;
    let list = |value: &Value| value.as_array().cloned().unwrap_or_default();
    let data = &report["data"][0];
    let sources: HashSet<Value> = list(&data["files"])
        .iter()
        .map(|file| file["filename"].clone())
        .collect();
    let mut hits = BTreeMap::new();
    for function in list(&data["functions"]) {
        for region in list(&function["regions"]) {
            let [line, column, end_line, end_column, count, file, _, kind] =
                std::array::from_fn(|i| region[i].as_u64().expect("LLVM region format"));
            let file = &function["filenames"][file as usize];
            if kind == CODE && sources.contains(file) {
                let place = (file.to_string(), line, column, end_line, end_column);
                *hits.entry(place).or_insert(0) += count;
            }
        }
    }
    hits.into_iter()
        .filter(|(_, count)| *count == 0)
        .map(|((file, line, column, ..), _)| format!("{}:{line}:{column}", file.trim_matches('"')))
        .collect()
}

pub fn execute(root: &Path, task: Task, selected: Option<&str>) -> Result<()> {
    let mut packages = crates(root)?;
    if let Some(name) = selected {
        packages.retain(|dir| dir.file_name().unwrap() == name);
        ensure!(!packages.is_empty(), "unknown Rust crate {name}");
    }
    for dir in packages {
        println!("==> {task:?} {}", dir.display());
        let cargo = || {
            let mut command = Command::new("cargo");
            command.current_dir(&dir);
            command
        };
        match task {
            Task::Check => {
                run(cargo().args(["fmt", "--check"]))?;
                run(cargo().arg("check-clippy"))?;
                run(cargo()
                    .args(["doc", "--locked", "--no-deps"])
                    .env("RUSTDOCFLAGS", "-D warnings"))?;
            }
            Task::Format => run(cargo().arg("fmt"))?,
            Task::Test => run(cargo().args(["test", "--quiet", "--locked"]))?,
            Task::Coverage => {
                let target = dir.join("target/llvm-cov-target");
                run(cargo()
                    .arg("check-coverage")
                    .env("CARGO_TARGET_DIR", &target))?;
                let report = cargo()
                    .args(["llvm-cov", "report", "--include-build-script", "--json"])
                    .env("CARGO_TARGET_DIR", &target)
                    .output()
                    .context("reading the coverage report")?;
                let report = serde_json::from_slice(&report.stdout)
                    .context("reading the coverage report")?;
                let missed = missed_regions(&report);
                ensure!(
                    missed.is_empty(),
                    "uncovered regions:\n{}",
                    missed.join("\n")
                );
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn missing_manifests_do_not_produce_a_successful_empty_run() {
        let dir = tempfile::tempdir().unwrap();
        let err = execute(dir.path(), Task::Coverage, None).unwrap_err();
        assert_eq!(
            err.downcast_ref::<std::io::Error>().unwrap().kind(),
            std::io::ErrorKind::NotFound
        );
        fs::create_dir(dir.path().join("scripts")).unwrap();
        assert_eq!(
            crates(dir.path()).unwrap_err().to_string(),
            "no Rust crates under scripts/"
        );
    }

    #[test]
    fn a_region_is_missed_only_when_no_compiled_copy_executed_it() {
        let copy = |first: u64, second: u64| {
            json!({"filenames": ["src/lib.rs", "/registry/macros.rs"], "regions": [
                [1, 1, 1, 9, first, 0, 0, 0],
                [2, 5, 2, 6, second, 0, 0, 0],
                [3, 1, 3, 2, 0, 0, 0, 3], // a gap, not code
                [4, 1, 4, 2, 0, 1, 0, 0], // another package
            ]})
        };
        let report = |copies: [Value; 2]| json!({"data": [{"files": [{"filename": "src/lib.rs"}], "functions": copies}]});
        assert!(missed_regions(&report([copy(1, 0), copy(0, 1)])).is_empty());
        assert_eq!(
            missed_regions(&report([copy(1, 0), copy(1, 0)])),
            ["src/lib.rs:2:5"]
        );
    }
}
