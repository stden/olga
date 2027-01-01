//! Local preview of the public site. Each connection has its own thread: a browser
//! opens several at once and keeps them alive, so none may wait for another to close.
use anyhow::{Context, Result};
use flate2::{Compression, write::GzEncoder};
use site_tools::{digest, re, root};
use std::collections::HashSet;
use std::io::{self, BufRead, BufReader, ErrorKind, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::{env, fs, path::Path, sync::Arc, thread};
use url::Url;

const MAX_HEAD_BYTES: u64 = 64 * 1024;

struct Reply {
    status: u16,
    headers: Vec<(&'static str, String)>,
    body: Vec<u8>,
}

impl Reply {
    fn empty(status: u16) -> Self {
        Self {
            status,
            headers: vec![],
            body: vec![],
        }
    }

    fn with_header(mut self, key: &'static str, value: impl Into<String>) -> Self {
        self.headers.push((key, value.into()));
        self
    }

    /// Serialize the response; HEAD keeps the Content-Length of the omitted body.
    fn into_bytes(self, head_only: bool) -> Vec<u8> {
        let mut head = format!("HTTP/1.1 {} \r\n", self.status);
        for (key, value) in &self.headers {
            head.push_str(&format!("{key}: {value}\r\n"));
        }
        head.push_str(&format!("Content-Length: {}\r\n\r\n", self.body.len()));
        let mut bytes = head.into_bytes();
        if !head_only {
            bytes.extend(self.body);
        }
        bytes
    }
}

fn html_policy(body: &[u8]) -> String {
    let html = String::from_utf8_lossy(body);
    let mut hashes = String::new();
    for cap in re!(r#"(?s)<script type="text/javascript">(.*?)</script>"#).captures_iter(&html) {
        hashes.push_str(&format!(" 'sha256-{}'", digest(&cap[1])));
    }
    format!(
        "default-src 'self'; style-src 'self'; script-src 'self'{hashes} https://www.clarity.ms https://scripts.clarity.ms; img-src 'self' data: blob: https://*.clarity.ms https://c.bing.com; connect-src 'self' https://*.clarity.ms https://c.bing.com; base-uri 'self'; form-action 'self'; frame-ancestors 'self'; object-src 'none'"
    )
}

fn public_file(path: &str) -> bool {
    re!(r"^/(?:assets/[A-Za-z0-9_.-]+\.(?:avif|webp|js|css)|(?:app|analytics|tools)\.min\.js|(?:contact-config|registration)\.js|(?:home|detail)\.min\.css|humans\.txt|favicon\.svg|(?:robots|llms|llms-full)\.txt|\.well-known/mcp/server-card\.json|sitemap\.xml)$").is_match(path)
}

fn content_type(file: &str) -> &'static str {
    match file.rsplit('.').next().unwrap() {
        "avif" => "image/avif",
        "css" => "text/css; charset=utf-8",
        "html" => "text/html; charset=utf-8",
        "json" => "application/json; charset=utf-8",
        "js" => "text/javascript; charset=utf-8",
        "svg" => "image/svg+xml",
        "txt" => "text/plain; charset=utf-8",
        "webp" => "image/webp",
        "xml" => "application/xml; charset=utf-8",
        _ => "application/octet-stream",
    }
}

fn serve(
    base: &Path,
    pages: &HashSet<String>,
    method: &str,
    uri: &str,
    gzip: bool,
) -> Result<Reply> {
    if !matches!(method, "GET" | "HEAD") {
        return Ok(Reply::empty(405).with_header("Allow", "GET, HEAD"));
    }
    let url = Url::parse("http://127.0.0.1").unwrap().join(uri)?;
    let path = url.path();
    if pages.contains(&format!("{path}/")) {
        let query = url.query().map(|q| format!("?{q}")).unwrap_or_default();
        return Ok(Reply::empty(308).with_header("Location", format!("{path}/{query}")));
    }
    let file = if path == "/" || pages.contains(path) {
        format!("{path}index.html")
    } else if public_file(path) {
        path.to_owned()
    } else {
        return Ok(Reply::empty(404));
    };
    let mut body = match fs::read(base.join(file.trim_start_matches('/'))) {
        Ok(data) => data,
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(Reply::empty(404)),
        Err(e) => return Err(e.into()),
    };
    let cache = if file.starts_with("/assets/") {
        "public, max-age=31536000, immutable"
    } else {
        "no-cache"
    };
    let mut reply = Reply::empty(200)
        .with_header("Content-Type", content_type(&file))
        .with_header("X-Content-Type-Options", "nosniff")
        .with_header("Cache-Control", cache);
    if file.ends_with(".html") {
        reply = reply.with_header("Content-Security-Policy", html_policy(&body));
    }
    if body.len() >= 256 && !file.ends_with(".avif") && !file.ends_with(".webp") {
        reply = reply.with_header("Vary", "Accept-Encoding");
        if gzip {
            let mut encoder = GzEncoder::new(Vec::new(), Compression::default());
            encoder.write_all(&body).expect("writing to memory");
            body = encoder.finish().expect("writing to memory");
            reply = reply.with_header("Content-Encoding", "gzip");
        }
    }
    reply.body = body;
    Ok(reply)
}

/// Read a request up to its blank line, or `None` once the client has disconnected.
fn read_head(reader: &mut impl BufRead) -> io::Result<Option<String>> {
    let mut reader = reader.take(MAX_HEAD_BYTES);
    let mut head = String::new();
    while !head.ends_with("\r\n\r\n") {
        if reader.read_line(&mut head)? == 0 {
            return Ok(None);
        }
    }
    Ok(Some(head))
}

fn handle_connection(stream: &TcpStream, base: &Path, pages: &HashSet<String>) -> io::Result<()> {
    // Only an optimization: the connection works without it.
    let _ = stream.set_nodelay(true);
    let mut reader = BufReader::new(stream);
    let mut writer = stream;
    while let Some(head) = read_head(&mut reader)? {
        let mut words = head.split_whitespace();
        let method = words.next().unwrap_or_default();
        let uri = words.next().unwrap_or_default();
        let gzip = re!(r"(?im)^accept-encoding:.*\bgzip\b").is_match(&head);
        let mut reply = serve(base, pages, method, uri, gzip).unwrap_or_else(|err| {
            eprintln!("Preview failed: {err}");
            Reply::empty(500)
        });
        // Request bodies are never read, so a rejected method also ends the connection.
        let close = reply.status == 405 || re!(r"(?im)^connection:.*\bclose\b").is_match(&head);
        if close {
            reply = reply.with_header("Connection", "close");
        }
        writer.write_all(&reply.into_bytes(method == "HEAD"))?;
        if close {
            break;
        }
    }
    Ok(())
}

fn main() -> Result<()> {
    let port = env::var("PORT");
    run(root(), port.as_deref().unwrap_or("4173"))
}

fn run(base: &'static Path, port: &str) -> Result<()> {
    let listener = listen(port.parse()?)?;
    preview(base, &listener)
}

fn listen(port: u16) -> Result<TcpListener> {
    TcpListener::bind(("127.0.0.1", port))
        .with_context(|| format!("binding preview to 127.0.0.1:{port} failed"))
}

fn preview(base: &'static Path, listener: &TcpListener) -> Result<()> {
    let sitemap = fs::read_to_string(base.join("sitemap.xml"))?;
    let mut pages = HashSet::new();
    for cap in re!(r"<loc>([^<]+)</loc>").captures_iter(&sitemap) {
        pages.insert(Url::parse(&cap[1])?.path().to_owned());
    }
    let pages = Arc::new(pages);
    let address = listener.local_addr().expect("a bound listener");
    println!("Preview listening at http://{address}/");
    loop {
        let (stream, _) = listener.accept()?;
        let pages = Arc::clone(&pages);
        // A failed connection affects only its own client.
        thread::spawn(move || handle_connection(&stream, base, &pages));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn has_header(reply: &Reply, key: &str, part: &str) -> bool {
        reply
            .headers
            .iter()
            .any(|(k, v)| *k == key && v.contains(part))
    }

    /// Serve a leaked fixture until the test process exits.
    fn start(base: &Path) -> Result<std::net::SocketAddr> {
        let base: &'static Path = Box::leak(base.into());
        let listener = listen(0).unwrap();
        let address = listener.local_addr().unwrap();
        thread::spawn(move || preview(base, &listener));
        Ok(address)
    }

    fn connect(address: std::net::SocketAddr) -> Result<TcpStream> {
        let socket = TcpStream::connect(address).unwrap();
        socket
            .set_read_timeout(Some(Duration::from_secs(5)))
            .unwrap();
        Ok(socket)
    }

    #[test]
    fn startup_reports_missing_and_malformed_sitemaps() {
        let dir = tempfile::tempdir().unwrap();
        let root: &'static Path = Box::leak(dir.path().into());
        let missing = run(root, "0").unwrap_err();
        assert_eq!(
            missing.downcast_ref::<io::Error>().unwrap().kind(),
            ErrorKind::NotFound
        );
        fs::write(root.join("sitemap.xml"), "<loc>/relative/</loc>").unwrap();
        let malformed = run(root, "0").unwrap_err();
        assert_eq!(
            malformed.downcast_ref::<url::ParseError>(),
            Some(&url::ParseError::RelativeUrlWithoutBase)
        );
    }

    #[test]
    fn request_head_limit_includes_the_terminator_and_resets_per_request() {
        let prefix = "GET / HTTP/1.1\r\nX-Test: ";
        let padding = "a".repeat(MAX_HEAD_BYTES as usize - prefix.len() - 4);
        let head = format!("{prefix}{padding}\r\n\r\n");
        let requests = head.repeat(2);
        let mut reader = requests.as_bytes();
        for _ in 0..2 {
            assert_eq!(
                read_head(&mut reader).unwrap().as_deref(),
                Some(head.as_str())
            );
        }
        assert_eq!(read_head(&mut reader).unwrap(), None);
        let oversized = format!("{prefix}{padding}x\r\n\r\n");
        assert_eq!(read_head(&mut oversized.as_bytes()).unwrap(), None);
        assert_eq!(read_head(&mut prefix.as_bytes()).unwrap(), None);
        assert_eq!(
            read_head(&mut &b"\xff\r\n\r\n"[..]).unwrap_err().kind(),
            ErrorKind::InvalidData
        );
    }

    #[test]
    fn connection_handler_reports_invalid_headers_and_closed_clients() {
        let listener = listen(0).unwrap();
        let mut client = connect(listener.local_addr().unwrap()).unwrap();
        let (server, _) = listener.accept().unwrap();
        client
            .write_all(b"GET / HTTP/1.1\r\nX-Test: \xff\r\n\r\n")
            .unwrap();
        client.shutdown(std::net::Shutdown::Write).unwrap();
        let err = handle_connection(&server, root(), &HashSet::new()).unwrap_err();
        assert_eq!(err.kind(), ErrorKind::InvalidData);

        let mut client = connect(listener.local_addr().unwrap()).unwrap();
        let (server, _) = listener.accept().unwrap();
        server.shutdown(std::net::Shutdown::Write).unwrap();
        client.write_all(b"GET / HTTP/1.1\r\n\r\n").unwrap();
        let err = handle_connection(&server, root(), &HashSet::new()).unwrap_err();
        assert_eq!(err.kind(), ErrorKind::BrokenPipe);
    }

    #[test]
    fn rejected_method_closes_the_connection_without_parsing_the_body_as_a_request() {
        let listener = listen(0).unwrap();
        let mut client = connect(listener.local_addr().unwrap()).unwrap();
        let (server, _) = listener.accept().unwrap();
        let body = "GET / HTTP/1.1\r\n\r\n";
        write!(
            client,
            "POST / HTTP/1.1\r\nContent-Length: {}\r\n\r\n{body}",
            body.len()
        )
        .unwrap();
        client.shutdown(std::net::Shutdown::Write).unwrap();
        handle_connection(&server, root(), &HashSet::new()).unwrap();
        drop(server);
        let mut reply = String::new();
        client.read_to_string(&mut reply).unwrap();
        assert!(reply.starts_with("HTTP/1.1 405 "));
        assert!(reply.contains("Allow: GET, HEAD\r\n"));
        assert!(reply.contains("Connection: close\r\n"));
        assert_eq!(reply.matches("HTTP/1.1").count(), 1);
        assert!(reply.ends_with("Content-Length: 0\r\n\r\n"));
    }

    #[test]
    fn only_public_files_and_pages_are_served() {
        let base = tempfile::tempdir().unwrap();
        let pages = HashSet::from(["/lessons/".to_owned()]);
        fs::write(base.path().join("private.txt"), "private").unwrap();
        for path in [
            "/private.txt",
            "/data/catalog.sql",
            "/assets/../private.txt",
            "/assets/missing.webp",
        ] {
            assert_eq!(
                serve(base.path(), &pages, "GET", path, false)
                    .unwrap()
                    .status,
                404
            );
        }
        let redirect = serve(base.path(), &pages, "GET", "/lessons?q=1", false).unwrap();
        assert_eq!(redirect.status, 308);
        assert!(has_header(&redirect, "Location", "/lessons/?q=1"));
        assert_eq!(
            serve(base.path(), &pages, "POST", "/", false)
                .unwrap()
                .status,
            405
        );
    }

    #[test]
    fn gzip_body_and_script_hash_represent_the_original_page() {
        let base = tempfile::tempdir().unwrap();
        let html = format!(
            r#"<script type="text/javascript">run()</script>{}"#,
            "x".repeat(256)
        );
        fs::write(base.path().join("index.html"), &html).unwrap();
        let plain = serve(base.path(), &HashSet::new(), "GET", "/", false).unwrap();
        assert!(!has_header(&plain, "Content-Encoding", ""));
        assert_eq!(plain.body, html.as_bytes());
        let reply = serve(base.path(), &HashSet::new(), "GET", "/", true).unwrap();
        assert!(has_header(&reply, "Content-Encoding", "gzip"));
        assert!(has_header(
            &reply,
            "Content-Security-Policy",
            &digest("run()")
        ));
        let mut original = String::new();
        flate2::read::GzDecoder::new(&reply.body[..])
            .read_to_string(&mut original)
            .unwrap();
        assert_eq!(original, html);
    }

    #[test]
    fn public_assets_have_expected_types_and_immutable_cache_headers() {
        for (extension, mime) in [
            ("avif", "image/avif"),
            ("css", "text/css"),
            ("json", "application/json"),
            ("js", "text/javascript"),
            ("svg", "image/svg+xml"),
            ("txt", "text/plain"),
            ("webp", "image/webp"),
            ("xml", "application/xml"),
            ("bin", "application/octet-stream"),
        ] {
            assert_eq!(
                content_type(&format!("asset.{extension}"))
                    .split(';')
                    .next(),
                Some(mime)
            );
        }
        let base = tempfile::tempdir().unwrap();
        fs::create_dir(base.path().join("assets")).unwrap();
        let stylesheet = "assets/holiday-0123456789ab.css";
        fs::write(base.path().join(stylesheet), ".snow{}").unwrap();
        let css = serve(
            base.path(),
            &HashSet::new(),
            "GET",
            &format!("/{stylesheet}"),
            false,
        )
        .unwrap();
        assert_eq!(css.status, 200);
        assert!(has_header(&css, "Content-Type", "text/css"));
        assert!(has_header(&css, "Cache-Control", "immutable"));
        assert_eq!(css.body, b".snow{}");
        fs::write(base.path().join("assets/image.webp"), vec![0; 512]).unwrap();
        let reply = serve(
            base.path(),
            &HashSet::new(),
            "HEAD",
            "/assets/image.webp",
            true,
        )
        .unwrap();
        assert_eq!(reply.status, 200);
        assert!(has_header(&reply, "Cache-Control", "immutable"));
        assert!(!has_header(&reply, "Content-Encoding", ""));
    }

    #[test]
    fn preview_serves_sitemap_pages_and_handles_read_failures() {
        let base = tempfile::tempdir().unwrap();
        let root = base.path();
        fs::write(
            root.join("sitemap.xml"),
            "<loc>https://example.test/page/</loc><loc>https://example.test/articles/topic/</loc>",
        )
        .unwrap();
        fs::create_dir(root.join("page")).unwrap();
        fs::write(root.join("page/index.html"), "content".repeat(64)).unwrap();
        fs::create_dir_all(root.join("articles/topic")).unwrap();
        fs::write(root.join("articles/topic/index.html"), "Theory").unwrap();
        fs::create_dir(root.join("favicon.svg")).unwrap();
        let address = start(root).unwrap();
        let request = |path: &str| -> Result<Vec<u8>> {
            let mut socket = connect(address).unwrap();
            let request = format!(
                "GET {path} HTTP/1.1\r\nHost: localhost\r\nAccept-Encoding: gzip\r\nConnection: close\r\n\r\n"
            );
            socket.write_all(request.as_bytes()).unwrap();
            let mut bytes = Vec::new();
            socket.read_to_end(&mut bytes).unwrap();
            Ok(bytes)
        };
        // A malformed URL must only fail that request. The next page still loads.
        let invalid = request("http://example.test:invalid/").unwrap();
        assert!(invalid.starts_with(b"HTTP/1.1 500"));
        let page = request("/page/").unwrap();
        let article = request("/articles/topic/").unwrap();
        assert!(article.starts_with(b"HTTP/1.1 200"));
        assert!(article.ends_with(b"Theory"));
        let failure = request("/favicon.svg").unwrap();
        let header = String::from_utf8_lossy(&page);
        assert!(header.starts_with("HTTP/1.1 200"));
        assert!(header.contains("Content-Encoding: gzip"));
        assert!(failure.starts_with(b"HTTP/1.1 500"));
    }

    #[test]
    fn every_open_connection_is_answered_while_the_others_stay_alive() {
        let base = tempfile::tempdir().unwrap();
        fs::write(base.path().join("sitemap.xml"), "").unwrap();
        fs::write(base.path().join("favicon.svg"), "<svg/>").unwrap();
        let address = start(base.path()).unwrap();
        let mut sockets = Vec::new();
        for _ in 0..32 {
            sockets.push(connect(address).unwrap());
        }
        // The second round reuses the same connections; HEAD must not send a body.
        for (method, body) in [("HEAD", ""), ("GET", "<svg/>")] {
            for socket in &mut sockets {
                write!(socket, "{method} /favicon.svg HTTP/1.1\r\nHost: x\r\n\r\n").unwrap();
            }
            for socket in &sockets {
                let mut reader = BufReader::new(socket);
                let head = read_head(&mut reader).unwrap().unwrap();
                assert!(head.starts_with("HTTP/1.1 200"));
                assert!(head.contains("Content-Length: 6\r\n"));
                let mut received = vec![0; body.len()];
                reader.read_exact(&mut received).unwrap();
                assert_eq!(received, body.as_bytes());
                assert!(reader.buffer().is_empty());
            }
        }
    }
}
