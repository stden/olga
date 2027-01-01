pub mod rust;

use anyhow::{Context, Result, ensure};
use nix::sys::signal::{Signal, killpg};
use nix::unistd::Pid;
use std::env;
use std::os::unix::process::CommandExt;
use std::path::Path;
use std::process::{Child, Command};
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::Duration;

static INTERRUPTED: AtomicBool = AtomicBool::new(false);

/// Called once, at the start of `main`.
pub fn enter_site() -> &'static Path {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(2)
        .unwrap();
    env::set_current_dir(root).expect("the checkout contains this crate");
    ctrlc::set_handler(|| INTERRUPTED.store(true, Ordering::Relaxed))
        .expect("the only signal handler");
    root
}

pub fn check_interrupt() -> Result<()> {
    ensure!(!INTERRUPTED.load(Ordering::Relaxed), "interrupted");
    Ok(())
}

// Keep test services and any grandchildren (npm, Playwright) in their own process groups.
pub struct Process(pub Child);

impl Process {
    pub fn spawn(command: &mut Command) -> Result<Self> {
        check_interrupt()?;
        let child = command
            .process_group(0)
            .spawn()
            .with_context(|| format!("starting {command:?}"))?;
        Ok(Self(child))
    }
}

impl Drop for Process {
    fn drop(&mut self) {
        if let Ok(None) = self.0.try_wait() {
            let _ = killpg(Pid::from_raw(self.0.id() as i32), Signal::SIGKILL);
            let _ = self.0.wait();
        }
    }
}

pub fn run(command: &mut Command) -> Result<()> {
    let mut process = Process::spawn(command)?;
    loop {
        check_interrupt()?;
        if let Some(status) = process.0.try_wait().expect("own child process") {
            ensure!(status.success(), "{command:?} failed ({status})");
            return Ok(());
        }
        thread::sleep(Duration::from_millis(50));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_interrupt_between_commands_prevents_the_next_one_from_starting() {
        INTERRUPTED.store(true, Ordering::Relaxed);
        let error = Process::spawn(&mut Command::new("true")).err().unwrap();
        INTERRUPTED.store(false, Ordering::Relaxed);
        assert_eq!(error.to_string(), "interrupted");
    }
}
