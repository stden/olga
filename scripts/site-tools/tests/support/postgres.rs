//! Each CLI test uses a new PostgreSQL schema. Never fall back to the application database.
use std::process::{Command, Output};
use std::sync::atomic::{AtomicUsize, Ordering};
use url::{Url, form_urlencoded};

pub struct TestSchema {
    name: String,
    url: Url,
    password: Option<String>,
}

fn psql(url: &Url, password: Option<&str>) -> Command {
    let mut command = Command::new("psql");
    if let Some(password) = password {
        command.env("PGPASSWORD", password);
    }
    command.args([
        "-X",
        "-w",
        "-qAt",
        "-v",
        "ON_ERROR_STOP=1",
        "-d",
        url.as_str(),
    ]);
    command
}

fn checked(output: std::io::Result<Output>) -> String {
    let result = output.expect("psql must be installed for PostgreSQL integration tests");
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    String::from_utf8(result.stdout).unwrap().trim().to_owned()
}

impl TestSchema {
    pub fn empty() -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let name = format!(
            "olga_cli_{}_{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        );
        let base = std::env::var("TEST_DATABASE_URL")
            .expect("set TEST_DATABASE_URL to a disposable PostgreSQL database");
        let mut url = Url::parse(&base).expect("invalid TEST_DATABASE_URL");
        assert!(matches!(url.scheme(), "postgresql" | "postgres"));
        // Keep credentials out of psql's argv and of captured CLI diagnostics.
        let mut params: Vec<_> = url.query_pairs().into_owned().collect();
        if let Some(raw) = url.password() {
            let pair = format!("password={}", raw.replace('+', "%2B").replace('&', "%26"));
            params.extend(form_urlencoded::parse(pair.as_bytes()).into_owned());
            url.set_password(None).unwrap();
        }
        let password = params
            .iter()
            .find(|(k, _)| k == "password")
            .map(|(_, v)| v.clone());
        params.retain(|(key, _)| !matches!(key.as_str(), "options" | "password"));
        url.query_pairs_mut()
            .clear()
            .extend_pairs(params)
            .append_pair("options", &format!("-csearch_path={name}"));

        // Construct the guard only after creation succeeds. A duplicate name must
        // never cause an existing schema to be removed during unwinding.
        checked(
            psql(&url, password.as_deref())
                .args(["-c", &format!("CREATE SCHEMA {name}")])
                .output(),
        );
        let schema = Self {
            name,
            url,
            password,
        };
        assert_eq!(schema.sql("SELECT current_schema()"), schema.name);
        schema
    }

    pub fn with_catalog() -> Self {
        let schema = Self::empty();
        checked(
            psql(&schema.url, schema.password.as_deref())
                .args(["-1", "-f"])
                .arg(site_tools::root().join("data/catalog.sql"))
                .output(),
        );
        schema
    }

    pub fn sql(&self, query: &str) -> String {
        checked(
            psql(&self.url, self.password.as_deref())
                .args(["-c", query])
                .output(),
        )
    }

    pub fn command(&self, binary: &str) -> Command {
        let mut cmd = Command::new(binary);
        if let Some(password) = &self.password {
            cmd.env("PGPASSWORD", password);
        }
        cmd.env("DATABASE_URL", self.url.as_str())
            .env_remove("CATALOG_DATABASE_URL");
        cmd
    }
}

impl Drop for TestSchema {
    fn drop(&mut self) {
        let result = psql(&self.url, self.password.as_deref())
            .args(["-c", &format!("DROP SCHEMA {} CASCADE", self.name)])
            .output();
        if !std::thread::panicking() {
            checked(result);
        }
    }
}
