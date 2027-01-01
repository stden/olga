mod templates;

use std::env;
use std::path::{Path, PathBuf};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    // PostgreSQL edits have no file timestamp. Reread public copy on every
    // build, but leave the generated file untouched when nothing changed.
    println!("cargo::rerun-if-changed=build.rs");
    println!("cargo::rerun-if-changed=templates.rs");
    println!("cargo::rerun-if-changed=postgres-content");
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap()).join("bot_copy.rs");
    templates::compile(
        |name| env::var(name).ok(),
        Path::new("/etc/olga/catalog.url"),
        &out,
    )
}
