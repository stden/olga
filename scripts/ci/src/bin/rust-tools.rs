use anyhow::{Result, bail};
use olga_ci::{
    enter_site,
    rust::{self, Task},
};
use std::env;

const USAGE: &str = "Usage: rust-tools <check|fmt|test|coverage> [crate-directory-name]";

fn main() -> Result<()> {
    let mut args = env::args().skip(1);
    let task = match args.next().as_deref() {
        Some("check") => Task::Check,
        Some("fmt") => Task::Format,
        Some("test") => Task::Test,
        Some("coverage") => Task::Coverage,
        Some("-h" | "--help") => {
            println!("{USAGE}");
            return Ok(());
        }
        _ => bail!(USAGE),
    };
    let selected = args.next();
    if args.next().is_some() {
        bail!(USAGE);
    }
    rust::execute(enter_site(), task, selected.as_deref())
}
