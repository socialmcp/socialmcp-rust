//! The client, its builder, and the request loop (headers, timeouts, retries).

use std::fmt;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, SystemTime};

use bytes::Bytes;
use reqwest::header::{
    HeaderMap, HeaderName, HeaderValue, ACCEPT, AUTHORIZATION, CONTENT_LENGTH, CONTENT_TYPE,
    USER_AGENT,
};
use reqwest::{Method, StatusCode, Url};
use serde::de::DeserializeOwned;
use serde::Serialize;
use tokio::io::{AsyncReadExt, AsyncSeekExt};

use crate::error::{Error, Result};
use crate::resources::{
    Accounts, LoginLinks, MediaResource, Networks, PostingTimes, Posts, SettingsResource, Uploads,
};
use crate::types::Me;

/// Where the API lives unless you say otherwise.
pub const DEFAULT_BASE_URL: &str = "https://getsocialmcp.com/api/v1";
/// This crate's version, sent in the `User-Agent` and `X-SocialMCP-Client` headers.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

const KEYS_URL: &str = "https://getsocialmcp.com/app/settings?section=developers";
const DEFAULT_TIMEOUT: Duration = Duration::from_secs(60);
const DEFAULT_MAX_RETRIES: u32 = 2;

/// The SocialMCP API client.
///
/// Cheap to clone (it shares one connection pool), and `Send + Sync`, so keep one and share it.
///
/// ```no_run
/// # async fn run() -> socialmcp::Result<()> {
/// use socialmcp::{Client, Network, PostCreateParams};
///
/// let client = Client::new()?; // reads SOCIALMCP_API_KEY
/// let post = client
///     .posts()
///     .create(PostCreateParams::new().text("Shipped dark mode today").networks([Network::X]))
///     .await?;
/// println!("{}", post.id);
/// # Ok(()) }
/// ```
#[derive(Clone)]
pub struct Client {
    inner: Arc<Inner>,
    timeout: Duration,
    max_retries: u32,
}

struct Inner {
    http: reqwest::Client,
    api_key: String,
    base_url: String,
    headers: HeaderMap,
}

impl fmt::Debug for Client {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Client")
            .field("api_key", &"[redacted]")
            .field("base_url", &self.inner.base_url)
            .field("timeout", &self.timeout)
            .field("max_retries", &self.max_retries)
            .finish()
    }
}

/// Builds a [`Client`]. Start from [`Client::builder`].
///
/// ```no_run
/// # fn run() -> socialmcp::Result<()> {
/// use std::time::Duration;
///
/// let client = socialmcp::Client::builder()
///     .api_key("smcp_...")
///     .timeout(Duration::from_secs(30))
///     .max_retries(3)
///     .build()?;
/// # Ok(()) }
/// ```
#[derive(Default)]
pub struct ClientBuilder {
    api_key: Option<String>,
    base_url: Option<String>,
    timeout: Option<Duration>,
    max_retries: Option<u32>,
    headers: HeaderMap,
    http: Option<reqwest::Client>,
}

impl fmt::Debug for ClientBuilder {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ClientBuilder")
            .field("api_key", &self.api_key.as_ref().map(|_| "[redacted]"))
            .field("base_url", &self.base_url)
            .field("timeout", &self.timeout)
            .field("max_retries", &self.max_retries)
            .field("headers", &self.headers)
            .field("http", &self.http)
            .finish()
    }
}

fn env(name: &str) -> Option<String> {
    std::env::var(name).ok().filter(|v| !v.is_empty())
}

impl ClientBuilder {
    /// Your API key. Defaults to the `SOCIALMCP_API_KEY` environment variable.
    pub fn api_key(mut self, key: impl Into<String>) -> Self {
        self.api_key = Some(key.into());
        self
    }

    /// Defaults to `SOCIALMCP_BASE_URL`, then `https://getsocialmcp.com/api/v1`.
    pub fn base_url(mut self, url: impl Into<String>) -> Self {
        self.base_url = Some(url.into());
        self
    }

    /// How long a request may take before it is abandoned. Default 60 seconds. Zero is refused by
    /// [`build`](Self::build), as `std` refuses a zero socket timeout: leave a call without a
    /// timeout by setting a long one.
    pub fn timeout(mut self, timeout: Duration) -> Self {
        self.timeout = Some(timeout);
        self
    }

    /// Retries after a network error, timeout or 5xx. Default 2.
    pub fn max_retries(mut self, max_retries: u32) -> Self {
        self.max_retries = Some(max_retries);
        self
    }

    /// An extra header sent with every API request.
    pub fn default_header(mut self, name: HeaderName, value: HeaderValue) -> Self {
        self.headers.insert(name, value);
        self
    }

    /// Your own `reqwest::Client` (for a proxy, custom TLS…). Its timeout is overridden per request.
    pub fn http_client(mut self, http: reqwest::Client) -> Self {
        self.http = Some(http);
        self
    }

    /// Builds the client. Fails when there is no API key, or the base URL isn't a URL.
    pub fn build(self) -> Result<Client> {
        let api_key = self.api_key.filter(|k| !k.is_empty()).or_else(|| env("SOCIALMCP_API_KEY")).ok_or_else(|| {
            Error::Config(format!(
                "No API key. Pass one with Client::builder().api_key(..) or set the SOCIALMCP_API_KEY environment variable. Create a key at {KEYS_URL}"
            ))
        })?;
        let base_url = self
            .base_url
            .or_else(|| env("SOCIALMCP_BASE_URL"))
            .unwrap_or_else(|| DEFAULT_BASE_URL.to_owned())
            .trim_end_matches('/')
            .to_owned();
        Url::parse(&base_url)
            .map_err(|e| Error::Config(format!("Invalid base URL {base_url:?}: {e}")))?;
        if self.timeout == Some(Duration::ZERO) {
            return Err(Error::Config(
                "The timeout can't be zero: every request would time out at once".to_owned(),
            ));
        }
        let http = match self.http {
            Some(h) => h,
            None => reqwest::Client::builder()
                .build()
                .map_err(|e| Error::Config(format!("Could not set up the HTTP client: {e}")))?,
        };
        Ok(Client {
            inner: Arc::new(Inner {
                http,
                api_key,
                base_url,
                headers: self.headers,
            }),
            timeout: self.timeout.unwrap_or(DEFAULT_TIMEOUT),
            max_retries: self.max_retries.unwrap_or(DEFAULT_MAX_RETRIES),
        })
    }
}

impl Client {
    /// A client with the API key from `SOCIALMCP_API_KEY` (and the base URL from
    /// `SOCIALMCP_BASE_URL`, if set). Fails with [`Error::Config`] when there is no key.
    pub fn new() -> Result<Self> {
        Self::builder().build()
    }

    /// Set the API key, base URL, timeout and retries yourself.
    pub fn builder() -> ClientBuilder {
        ClientBuilder::default()
    }

    /// The API base URL, e.g. `https://getsocialmcp.com/api/v1`.
    pub fn base_url(&self) -> &str {
        &self.inner.base_url
    }

    /// How long a request may take.
    pub fn timeout(&self) -> Duration {
        self.timeout
    }

    /// Retries after a network error, timeout or 5xx.
    pub fn max_retries(&self) -> u32 {
        self.max_retries
    }

    /// A copy of this client with another timeout, for one call or a few.
    ///
    /// ```no_run
    /// # async fn run(client: socialmcp::Client) -> socialmcp::Result<()> {
    /// use std::time::Duration;
    /// let me = client.with_timeout(Duration::from_secs(5)).with_max_retries(0).me().await?;
    /// # Ok(()) }
    /// ```
    ///
    /// # Panics
    ///
    /// If `timeout` is zero, which would make every request time out at once.
    pub fn with_timeout(&self, timeout: Duration) -> Client {
        assert!(
            !timeout.is_zero(),
            "socialmcp: the timeout can't be zero: every request would time out at once"
        );
        Client {
            timeout,
            ..self.clone()
        }
    }

    /// A copy of this client with another number of retries.
    pub fn with_max_retries(&self, max_retries: u32) -> Client {
        Client {
            max_retries,
            ..self.clone()
        }
    }

    /// Who you are, your settings, connected accounts, and your plan with what you've used.
    pub async fn me(&self) -> Result<Me> {
        self.send(Request::new(Method::GET, "/me")).await
    }

    /// Networks you can post to, and their limits.
    pub fn networks(&self) -> Networks<'_> {
        Networks::new(self)
    }

    /// Your posting settings.
    pub fn settings(&self) -> SettingsResource<'_> {
        SettingsResource::new(self)
    }

    /// Your connected social accounts.
    pub fn accounts(&self) -> Accounts<'_> {
        Accounts::new(self)
    }

    /// Your posting slots: the times you like to post, which work like a queue.
    pub fn posting_times(&self) -> PostingTimes<'_> {
        PostingTimes::new(self)
    }

    /// Links that open the dashboard already signed in.
    pub fn login_links(&self) -> LoginLinks<'_> {
        LoginLinks::new(self)
    }

    /// Create, schedule, list, edit and delete posts.
    pub fn posts(&self) -> Posts<'_> {
        Posts::new(self)
    }

    /// Images and videos.
    pub fn media(&self) -> MediaResource<'_> {
        MediaResource::new(self)
    }

    /// Raw upload links. Most people want [`MediaResource::upload`].
    pub fn uploads(&self) -> Uploads<'_> {
        Uploads::new(self)
    }

    /// Sends a request, retrying what is safe to retry, and parses the JSON answer.
    pub(crate) async fn send<T: DeserializeOwned>(&self, req: Request) -> Result<T> {
        let url = self.url_for(&req)?;
        let mut attempt: u32 = 0;
        loop {
            let err = match self.attempt(&req, url.clone()).await {
                Ok(res) => {
                    let status = res.status();
                    let headers = res.headers().clone();
                    match res.bytes().await {
                        Ok(body) if status.is_success() => return decode(&body),
                        Ok(body) => {
                            let err = Error::from_response(status.as_u16(), &body, headers.clone());
                            if attempt < self.max_retries && retryable_status(status) {
                                tokio::time::sleep(
                                    retry_after(&headers).unwrap_or_else(|| backoff(attempt)),
                                )
                                .await;
                                attempt += 1;
                                continue;
                            }
                            return Err(err);
                        }
                        Err(e) => self.transport_error(e),
                    }
                }
                Err(e) => e,
            };
            if attempt < self.max_retries && err.is_connection() {
                tokio::time::sleep(backoff(attempt)).await;
                attempt += 1;
                continue;
            }
            return Err(err);
        }
    }

    fn url_for(&self, req: &Request) -> Result<Url> {
        let raw = match &req.dest {
            Dest::Api(path) => format!("{}{}", self.inner.base_url, path),
            Dest::Link(url) => url.clone(),
        };
        let mut url =
            Url::parse(&raw).map_err(|e| Error::Config(format!("Invalid URL {raw:?}: {e}")))?;
        if !req.query.is_empty() {
            let mut q = url.query_pairs_mut();
            for (k, v) in &req.query {
                q.append_pair(k, v);
            }
        }
        Ok(url)
    }

    async fn attempt(&self, req: &Request, url: Url) -> Result<reqwest::Response> {
        let mut rb = self
            .inner
            .http
            .request(req.method.clone(), url)
            .timeout(self.timeout)
            .header(ACCEPT, "application/json");
        // Upload links take no key and no extra headers: the link is the permission.
        // Your default headers go first; the SDK's own replace any of the same name.
        if let Dest::Api(_) = req.dest {
            let mut headers = self.inner.headers.clone();
            headers.insert(
                USER_AGENT,
                HeaderValue::from_static(concat!("socialmcp-rust/", env!("CARGO_PKG_VERSION"))),
            );
            headers.insert(
                HeaderName::from_static("x-socialmcp-client"),
                HeaderValue::from_static(concat!("rust/", env!("CARGO_PKG_VERSION"))),
            );
            let mut auth = HeaderValue::try_from(format!("Bearer {}", self.inner.api_key))
                .map_err(|_| {
                    Error::Config(
                        "The API key has characters a header can't carry (a newline?)".to_owned(),
                    )
                })?;
            auth.set_sensitive(true);
            headers.insert(AUTHORIZATION, auth);
            rb = rb.headers(headers);
        }
        rb = match &req.body {
            Body::None => rb,
            Body::Json(bytes) => rb
                .header(CONTENT_TYPE, "application/json")
                .body(bytes.clone()),
            Body::Bytes(bytes) => rb
                .header(CONTENT_TYPE, "application/octet-stream")
                .body(bytes.clone()),
            Body::File { path, offset, len } => {
                let stream = file_part(path, *offset, *len).await?;
                rb.header(CONTENT_TYPE, "application/octet-stream")
                    .header(CONTENT_LENGTH, *len)
                    .body(reqwest::Body::wrap_stream(stream))
            }
            Body::Multipart {
                file,
                filename,
                content_type,
                alt,
            } => {
                let part = reqwest::multipart::Part::stream_with_length(
                    reqwest::Body::from(file.clone()),
                    file.len() as u64,
                )
                .file_name(filename.clone())
                .mime_str(content_type)
                .map_err(|e| {
                    Error::Config(format!("Invalid content type {content_type:?}: {e}"))
                })?;
                let mut form = reqwest::multipart::Form::new().part("file", part);
                if let Some(alt) = alt {
                    form = form.text("alt", alt.clone());
                }
                rb.multipart(form)
            }
        };
        rb.send().await.map_err(|e| self.transport_error(e))
    }

    fn transport_error(&self, e: reqwest::Error) -> Error {
        if e.is_timeout() {
            Error::Timeout {
                after: self.timeout,
                source: Some(e),
            }
        } else if e.is_builder() {
            Error::Config(format!("Could not build the request: {e}"))
        } else {
            let mut message = e.to_string();
            let mut src = std::error::Error::source(&e);
            while let Some(s) = src {
                message = format!("{message}: {s}");
                src = s.source();
            }
            Error::Connection {
                message,
                source: Some(e),
            }
        }
    }
}

/// How much of a file is read at a time while uploading it: big enough that a 1 GB video takes
/// a few thousand reads, not a quarter of a million.
const UPLOAD_CHUNK: usize = 256 * 1024;

/// `len` bytes of the file at `path` from `offset`, as a stream of chunks read as they are sent.
async fn file_part(
    path: &std::path::Path,
    offset: u64,
    len: u64,
) -> Result<tokio_util::io::ReaderStream<tokio::io::Take<tokio::fs::File>>> {
    let mut file = tokio::fs::File::open(path).await?;
    file.seek(std::io::SeekFrom::Start(offset)).await?;
    Ok(tokio_util::io::ReaderStream::with_capacity(
        file.take(len),
        UPLOAD_CHUNK,
    ))
}

fn decode<T: DeserializeOwned>(body: &[u8]) -> Result<T> {
    let body: &[u8] = if body.is_empty() { b"null" } else { body };
    serde_json::from_slice(body).map_err(|source| Error::Decode {
        source,
        body: String::from_utf8_lossy(body).into_owned(),
    })
}

fn retryable_status(status: StatusCode) -> bool {
    matches!(status.as_u16(), 408 | 500 | 502 | 503 | 504)
}

/// 0.5 s × 2^attempt, capped at 8 s, minus up to a quarter of jitter.
fn backoff(attempt: u32) -> Duration {
    let base = (500u64.saturating_mul(1u64 << attempt.min(16))).min(8_000) as f64;
    Duration::from_millis((base * (0.75 + fastrand::f64() * 0.25)) as u64)
}

/// `Retry-After` in seconds or as an HTTP date, capped at 60 s.
fn retry_after(headers: &HeaderMap) -> Option<Duration> {
    let v = headers
        .get(reqwest::header::RETRY_AFTER)?
        .to_str()
        .ok()?
        .trim();
    let wait = if let Ok(secs) = v.parse::<f64>() {
        if !secs.is_finite() {
            return None;
        }
        Duration::from_secs_f64(secs.clamp(0.0, 60.0))
    } else {
        let at = httpdate::parse_http_date(v).ok()?;
        at.duration_since(SystemTime::now())
            .unwrap_or(Duration::ZERO)
    };
    Some(wait.min(Duration::from_secs(60)))
}

pub(crate) enum Dest {
    /// A path under the base URL, sent with the API key.
    Api(String),
    /// A full upload link, sent without the API key.
    Link(String),
}

pub(crate) enum Body {
    None,
    Json(Bytes),
    Bytes(Bytes),
    /// `len` bytes of a file from `offset`, streamed from disk on each attempt.
    File {
        path: PathBuf,
        offset: u64,
        len: u64,
    },
    Multipart {
        file: Bytes,
        filename: String,
        content_type: String,
        alt: Option<String>,
    },
}

pub(crate) struct Request {
    method: Method,
    dest: Dest,
    query: Vec<(&'static str, String)>,
    body: Body,
}

impl Request {
    pub(crate) fn new(method: Method, path: impl Into<String>) -> Self {
        Request {
            method,
            dest: Dest::Api(path.into()),
            query: Vec::new(),
            body: Body::None,
        }
    }

    pub(crate) fn link(method: Method, url: impl Into<String>) -> Self {
        Request {
            method,
            dest: Dest::Link(url.into()),
            query: Vec::new(),
            body: Body::None,
        }
    }

    pub(crate) fn json(mut self, body: &impl Serialize) -> Result<Self> {
        let bytes = serde_json::to_vec(body)
            .map_err(|e| Error::Config(format!("Could not encode the request: {e}")))?;
        self.body = Body::Json(bytes.into());
        Ok(self)
    }

    pub(crate) fn body(mut self, body: Body) -> Self {
        self.body = body;
        self
    }

    pub(crate) fn query(mut self, key: &'static str, value: Option<impl ToString>) -> Self {
        if let Some(v) = value {
            self.query.push((key, v.to_string()));
        }
        self
    }
}

/// Percent-encodes one path segment (like `encodeURIComponent`).
pub(crate) fn enc(segment: &str) -> String {
    let mut out = String::with_capacity(segment.len());
    for b in segment.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn retry_after_reads_seconds_and_http_dates() {
        let mut h = HeaderMap::new();
        assert_eq!(retry_after(&h), None);
        h.insert("retry-after", HeaderValue::from_static("2"));
        assert_eq!(retry_after(&h), Some(Duration::from_secs(2)));
        h.insert("retry-after", HeaderValue::from_static("3600"));
        assert_eq!(retry_after(&h), Some(Duration::from_secs(60)));
        let soon = httpdate::fmt_http_date(SystemTime::now() + Duration::from_secs(10));
        h.insert("retry-after", HeaderValue::from_str(&soon).unwrap());
        let d = retry_after(&h).unwrap();
        assert!(
            d > Duration::from_secs(8) && d <= Duration::from_secs(10),
            "{d:?}"
        );
        let past = httpdate::fmt_http_date(SystemTime::now() - Duration::from_secs(10));
        h.insert("retry-after", HeaderValue::from_str(&past).unwrap());
        assert_eq!(retry_after(&h), Some(Duration::ZERO));
        h.insert("retry-after", HeaderValue::from_static("soon"));
        assert_eq!(retry_after(&h), None);
        // Numbers that aren't finite fall back to backoff.
        for v in ["inf", "-inf", "NaN", "infinity"] {
            h.insert("retry-after", HeaderValue::from_static(v));
            assert_eq!(retry_after(&h), None, "{v}");
        }
    }

    #[test]
    fn backoff_doubles_and_caps() {
        for (attempt, max) in [
            (0, 500),
            (1, 1000),
            (2, 2000),
            (4, 8000),
            (10, 8000),
            (40, 8000),
        ] {
            let d = backoff(attempt).as_millis() as u64;
            assert!(d <= max && d >= max * 3 / 4, "attempt {attempt}: {d}");
        }
    }

    #[tokio::test]
    async fn reads_upload_parts_from_disk_in_large_chunks() {
        use futures::StreamExt;
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("video.mp4");
        let bytes: Vec<u8> = (0..1024 * 1024).map(|i| (i % 251) as u8).collect();
        std::fs::write(&path, &bytes).unwrap();
        let offset = 100;
        let len = 600 * 1024;
        let chunks: Vec<Bytes> = file_part(&path, offset, len)
            .await
            .unwrap()
            .map(|c| c.unwrap())
            .collect()
            .await;
        assert_eq!(chunks[0].len(), UPLOAD_CHUNK);
        assert!(chunks.len() <= 3, "{} chunks", chunks.len());
        let joined: Vec<u8> = chunks.concat();
        assert_eq!(joined, bytes[offset as usize..(offset + len) as usize]);
    }

    #[test]
    fn encodes_path_segments() {
        assert_eq!(enc("pst_1"), "pst_1");
        assert_eq!(enc("a/b c?"), "a%2Fb%20c%3F");
    }
}
