//! Shared authenticated requests for the Agent and Sonar reports.

use jiff::{Timestamp, ZonedDateTime, tz::TimeZone};
use reqwest::blocking::{Client, RequestBuilder};
use serde_json::Value;
use std::time::Duration;

pub const SITE_DOMAIN: &str = "osancara.com";
// Embedded at compile time, so reports do not depend on the host's zoneinfo files.
static BERLIN: TimeZone = jiff::tz::get!("Europe/Berlin");

pub fn berlin_now() -> ZonedDateTime {
    Timestamp::now().to_zoned_datetime(BERLIN.clone())
}

/// ISO 8601 week that names the report files, such as `2026-W52`.
pub fn iso_week(time: &ZonedDateTime) -> String {
    time.strftime("%G-W%V").to_string()
}

/// Do not include request headers, response bodies or provider error details in reports.
#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum ProviderError {
    #[error("Perplexity вернула HTTP {0}.")]
    Http(u16),
    #[error("Не удалось получить или прочитать ответ Perplexity.")]
    Unreadable,
    #[error("{0}")]
    Invalid(&'static str),
}

impl ProviderError {
    pub fn pauses_batch(&self) -> bool {
        matches!(self, Self::Http(400..=404 | 429 | 500..))
    }
}

impl From<reqwest::Error> for ProviderError {
    fn from(_: reqwest::Error) -> Self {
        Self::Unreadable
    }
}

pub struct ApiKey(String);

impl ApiKey {
    pub fn parse(text: &str) -> Option<Self> {
        let value = text.trim();
        (!value.is_empty()).then(|| Self(value.to_owned()))
    }

    pub fn from_env() -> Option<Self> {
        Self::parse(&std::env::var("PERPLEXITY_API_KEY").ok()?)
    }
}

pub struct Perplexity {
    client: Client,
    key: ApiKey,
}

impl Perplexity {
    pub fn new(key: ApiKey) -> Result<Self, ProviderError> {
        Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .map(|client| Self { client, key })
            .map_err(ProviderError::from)
    }

    pub fn post(&self, url: &str, body: &Value, seconds: u64) -> RequestBuilder {
        self.client
            .post(url)
            .bearer_auth(&self.key.0)
            .timeout(Duration::from_secs(seconds))
            .json(body)
    }
}

pub fn send(request: RequestBuilder) -> Result<Value, ProviderError> {
    let response = request.send()?;
    if !response.status().is_success() {
        return Err(ProviderError::Http(response.status().as_u16()));
    }
    response.json().map_err(ProviderError::from)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn berlin_weeks_and_offsets_follow_iso_years_and_daylight_saving() {
        for (utc, week, offset) in [
            ("2027-01-03T22:59:59Z", "2026-W53", "+01:00"),
            ("2027-01-03T23:00:00Z", "2027-W01", "+01:00"),
            ("2026-07-05T22:00:00Z", "2026-W28", "+02:00"),
        ] {
            let time = utc
                .parse::<Timestamp>()
                .unwrap()
                .to_zoned_datetime(BERLIN.clone());
            assert_eq!(iso_week(&time), week);
            assert_eq!(time.strftime("%:z").to_string(), offset);
        }
        assert_eq!(berlin_now().time_zone(), &BERLIN);
    }
    use serde_json::json;
    use std::{
        io::{Read, Write},
        net::TcpListener,
        thread,
    };

    // Exercise the HTTP client on loopback only. No API credentials leave the process.
    fn local_response(status: u16, body: &'static str) -> Result<Value, ProviderError> {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/", listener.local_addr().unwrap());
        let stub = thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut request = Vec::new();
            while !request.ends_with(b"\r\n\r\n{}") {
                let mut bytes = [0; 1024];
                let count = stream.read(&mut bytes).unwrap();
                assert!(count > 0);
                request.extend_from_slice(&bytes[..count]);
            }
            write!(
                stream,
                "HTTP/1.1 {status} mock\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            )
            .unwrap();
        });
        let client = Perplexity::new(ApiKey::parse("test-key").unwrap()).unwrap();
        let result = send(client.post(&url, &json!({}), 2));
        stub.join().unwrap();
        result
    }

    #[test]
    fn parses_json_without_leaking_provider_errors() {
        assert_eq!(
            local_response(200, r#"{"status":"completed"}"#),
            Ok(json!({"status":"completed"}))
        );
        assert_eq!(
            local_response(200, "bad JSON"),
            Err(ProviderError::Unreadable)
        );
        assert_eq!(
            local_response(418, "secret text"),
            Err(ProviderError::Http(418))
        );
        let client = Perplexity::new(ApiKey::parse("  test-key ").unwrap()).unwrap();
        let invalid = client.post("invalid URL", &json!({}), 1);
        assert_eq!(send(invalid), Err(ProviderError::Unreadable));
        assert!(ApiKey::parse("   ").is_none());
    }

    #[test]
    fn pauses_only_for_fatal_provider_statuses() {
        for code in [400, 401, 402, 403, 404, 429, 500, 503] {
            assert!(ProviderError::Http(code).pauses_batch());
        }
        for code in [405, 408, 418, 422] {
            assert!(!ProviderError::Http(code).pauses_batch());
        }
        assert!(!ProviderError::Unreadable.pauses_batch());
    }
}
