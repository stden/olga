//! A mock HTTP server and a disposable PostgreSQL schema for the integration tests.
#![allow(dead_code)]

use deadpool_postgres::Pool;
use olga_telegram_bot::db::{connect, create_tables};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

pub type Handler = Arc<dyn Fn(&str, &str) -> (u16, String) + Send + Sync>;
pub type Log = Arc<Mutex<Vec<(String, String)>>>;

pub struct MockServer {
    pub base: String,
    pub log: Log,
}

impl MockServer {
    /// Starts a server whose handler receives `(last path segment, request body)`.
    pub fn start<F>(handler: F) -> Self
    where
        F: Fn(&str, &str) -> (u16, String) + Send + Sync + 'static,
    {
        let handler: Handler = Arc::new(handler);
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind mock server");
        let base = format!("http://{}", listener.local_addr().expect("local addr"));
        let log: Log = Arc::new(Mutex::new(Vec::new()));
        let thread_log = Arc::clone(&log);
        thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let h = Arc::clone(&handler);
                let l = Arc::clone(&thread_log);
                thread::spawn(move || serve(stream, &h, &l));
            }
        });
        Self { base, log }
    }

    /// Always answers with the same status/body.
    pub fn fixed(status: u16, body: &str) -> Self {
        let body = body.to_string();
        Self::start(move |_, _| (status, body.clone()))
    }

    pub fn bodies(&self, method: &str) -> Vec<String> {
        bodies(&self.log, method)
    }

    pub fn count(&self, method: &str) -> usize {
        self.bodies(method).len()
    }
}

pub fn bodies(log: &Log, method: &str) -> Vec<String> {
    log.lock()
        .expect("mock log")
        .iter()
        .filter(|(m, _)| m == method)
        .map(|(_, b)| b.clone())
        .collect()
}

/// Polls `cond` every 5 ms for up to 10 s.
pub async fn wait_until<F: Fn() -> bool>(cond: F) {
    let deadline = Instant::now() + Duration::from_secs(10);
    while !cond() {
        assert!(Instant::now() < deadline, "condition not reached in time");
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
}

fn read_chunked(reader: &mut BufReader<TcpStream>) -> Vec<u8> {
    let mut out = Vec::new();
    loop {
        let mut size_line = String::new();
        if reader.read_line(&mut size_line).unwrap_or(0) == 0 {
            break;
        }
        let size = usize::from_str_radix(size_line.trim().split(';').next().unwrap_or("0"), 16)
            .unwrap_or(0);
        let mut chunk = vec![0_u8; size + 2];
        if reader.read_exact(&mut chunk).is_err() {
            break;
        }
        if size == 0 {
            break;
        }
        out.extend_from_slice(&chunk[..size]);
    }
    out
}

fn serve(stream: TcpStream, handler: &Handler, log: &Log) {
    let Ok(read_half) = stream.try_clone() else {
        return;
    };
    let mut reader = BufReader::new(read_half);
    let mut request_line = String::new();
    if reader.read_line(&mut request_line).unwrap_or(0) == 0 {
        return;
    }
    let path = request_line
        .split_whitespace()
        .nth(1)
        .unwrap_or("")
        .to_string();

    let mut content_length = 0_usize;
    let mut chunked = false;
    loop {
        let mut header = String::new();
        if reader.read_line(&mut header).unwrap_or(0) == 0 {
            break;
        }
        let line = header.trim_end().to_ascii_lowercase();
        if line.is_empty() {
            break;
        }
        if let Some(v) = line.strip_prefix("content-length:") {
            content_length = v.trim().parse().unwrap_or(0);
        }
        if line.starts_with("transfer-encoding:") && line.contains("chunked") {
            chunked = true;
        }
    }

    let body_bytes = if chunked {
        read_chunked(&mut reader)
    } else {
        let mut buf = vec![0_u8; content_length];
        let _ = reader.read_exact(&mut buf);
        buf
    };
    let body = String::from_utf8_lossy(&body_bytes).into_owned();
    let method = path.rsplit('/').next().unwrap_or("").to_string();
    log.lock()
        .expect("mock log")
        .push((method.clone(), body.clone()));

    let (status, resp) = handler(&method, &body);
    let mut out = stream;
    let _ = write!(
        out,
        "HTTP/1.1 {status} Mock\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{resp}",
        resp.len()
    );
    let _ = out.flush();
}

static TMP_COUNTER: AtomicUsize = AtomicUsize::new(0);

/// Creates a fresh, unique temporary directory for one test.
pub fn temp_dir(tag: &str) -> PathBuf {
    let n = TMP_COUNTER.fetch_add(1, Ordering::SeqCst);
    let dir = std::env::temp_dir().join(format!(
        "olga-bot-{tag}-{}-{n}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0)
    ));
    std::fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

pub const OK_MESSAGE: &str = r#"{"ok":true,"result":{"message_id":1}}"#;
pub const OK_TRUE: &str = r#"{"ok":true,"result":true}"#;

pub fn openai_reply(text: &str) -> String {
    serde_json::json!({
        "choices": [{ "message": { "role": "assistant", "content": text } }]
    })
    .to_string()
}

/// Bot tables in a schema of their own, dropped at the end of the test.
pub struct TestDb {
    pub url: String,
    pub pool: Pool,
    schema: String,
}

impl TestDb {
    pub async fn new() -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let schema = format!(
            "bot_test_{}_{}_{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        );
        let base = std::env::var("TEST_DATABASE_URL")
            .expect("set TEST_DATABASE_URL to a disposable PostgreSQL database");
        let separator = if base.contains('?') { '&' } else { '?' };
        let url = format!("{base}{separator}options=-csearch_path%3D{schema}");
        let pool = connect(&url).expect("valid TEST_DATABASE_URL");
        let db = Self { url, pool, schema };
        db.sql(&format!("CREATE SCHEMA {}", db.schema)).await;
        create_tables(&db.pool).await.expect("create tables");
        db
    }

    pub async fn sql(&self, statements: &str) {
        let client = self.pool.get().await.expect("connect to PostgreSQL");
        client.batch_execute(statements).await.expect(statements);
    }

    /// Adds the catalog table that the bot searches.
    pub async fn add_catalog(&self, title: &str, url: &str, text: &str) {
        self.sql(
            "CREATE TABLE IF NOT EXISTS search_documents (
               doc_id INTEGER GENERATED ALWAYS AS IDENTITY, title TEXT NOT NULL, url TEXT NOT NULL,
               text TEXT NOT NULL, search_blob TEXT NOT NULL, title_blob TEXT NOT NULL)",
        )
        .await;
        let client = self.pool.get().await.expect("connect to PostgreSQL");
        client
            .execute(
                "INSERT INTO search_documents (title, url, text, search_blob, title_blob)
                 VALUES ($1, $2, $3, $4, $5)",
                &[
                    &title,
                    &url,
                    &text,
                    &text.to_lowercase(),
                    &title.to_lowercase(),
                ],
            )
            .await
            .expect("insert document");
    }
}

impl Drop for TestDb {
    fn drop(&mut self) {
        let (url, schema) = (self.url.clone(), self.schema.clone());
        // A test runtime cannot block, so the cleanup runs in its own thread.
        let cleanup = thread::spawn(move || {
            tokio::runtime::Runtime::new().unwrap().block_on(async {
                let client = connect(&url).unwrap().get().await.unwrap();
                let drop_schema = format!("DROP SCHEMA {schema} CASCADE");
                client.batch_execute(&drop_schema).await.unwrap();
            });
        });
        let _ = cleanup.join();
    }
}
