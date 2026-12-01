//! The error type every call returns.

use std::time::Duration;

use reqwest::header::HeaderMap;
use serde_json::{Map, Value};

/// A `Result` whose error is [`Error`].
pub type Result<T, E = Error> = std::result::Result<T, E>;

/// Everything that can go wrong in a call.
///
/// When the API says no you get [`Error::Api`] with a stable `code` to branch on (e.g. `too_long`,
/// `account_not_connected`). The `is_*` helpers and [`Error::kind`] sort errors by HTTP status.
///
/// ```no_run
/// # async fn run(client: socialmcp::Client) -> socialmcp::Result<()> {
/// use socialmcp::{Error, PostCreateParams};
///
/// match client.posts().create(PostCreateParams::new().text("Hello")).await {
///     Ok(post) => println!("{}", post.id),
///     Err(e) if e.is_rate_limit() => println!("posting limit reached"),
///     Err(Error::Api { code, message, .. }) if code == "too_long" => println!("{message}"),
///     Err(e) => return Err(e),
/// }
/// # Ok(()) }
/// ```
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum Error {
    /// The API answered with an error status.
    #[error("{message} (HTTP {status}, {code})")]
    Api {
        /// The HTTP status, e.g. 422.
        status: u16,
        /// Stable code to branch on, e.g. `too_long`. `unknown` when the body wasn't the usual JSON.
        code: String,
        /// What went wrong, in words.
        message: String,
        /// More about it, e.g. `{"network": "x", "length": 312}`.
        details: Option<Map<String, Value>>,
        /// The response headers.
        headers: Box<HeaderMap>,
    },

    /// The request never got an answer (network down, DNS, connection reset…).
    #[error("could not reach SocialMCP: {message}")]
    Connection {
        /// What happened.
        message: String,
        /// The underlying HTTP client error.
        #[source]
        source: Option<reqwest::Error>,
    },

    /// The request took longer than the timeout.
    #[error("request timed out after {after:?}")]
    Timeout {
        /// The timeout that ran out.
        after: Duration,
        /// The underlying HTTP client error.
        #[source]
        source: Option<reqwest::Error>,
    },

    /// The client is set up wrong (no API key, a bad base URL…).
    #[error("{0}")]
    Config(String),

    /// Reading a file to upload failed.
    #[error("could not read the file to upload: {0}")]
    Io(#[from] std::io::Error),

    /// What you asked for can't be sent, e.g. an empty file to upload. Nothing was sent.
    #[error("{0}")]
    InvalidInput(String),

    /// The API's answer can't be right, e.g. an upload link whose parts don't fit the file.
    #[error("unexpected answer from the API: {0}")]
    InvalidResponse(String),

    /// The API answered with a success status but a body this version can't read.
    #[error("could not read the API's answer: {source}")]
    Decode {
        /// The parse error.
        #[source]
        source: serde_json::Error,
        /// The body as text.
        body: String,
    },
}

/// What kind of error an [`Error`] is, by HTTP status. Handy in a `match`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum ErrorKind {
    /// 400.
    BadRequest,
    /// 401: the API key is missing or wrong.
    Authentication,
    /// 403.
    PermissionDenied,
    /// 404.
    NotFound,
    /// 409: conflicts with the current state (e.g. account not connected).
    Conflict,
    /// 410.
    Gone,
    /// 413.
    PayloadTooLarge,
    /// 415.
    UnsupportedMediaType,
    /// 422: invalid request (e.g. too long for the network).
    UnprocessableEntity,
    /// 429: a posting limit. Not retried.
    RateLimit,
    /// 5xx.
    InternalServer,
    /// Another HTTP error status.
    OtherApi,
    /// No answer.
    Connection,
    /// No answer in time.
    Timeout,
    /// Client set up wrong.
    Config,
    /// File read failed.
    Io,
    /// Nothing sent: the input can't be sent.
    InvalidInput,
    /// Unreadable success body.
    Decode,
    /// An answer that can't be right.
    InvalidResponse,
}

impl Error {
    /// What kind of error this is.
    pub fn kind(&self) -> ErrorKind {
        match self {
            Error::Api { status, .. } => match status {
                400 => ErrorKind::BadRequest,
                401 => ErrorKind::Authentication,
                403 => ErrorKind::PermissionDenied,
                404 => ErrorKind::NotFound,
                409 => ErrorKind::Conflict,
                410 => ErrorKind::Gone,
                413 => ErrorKind::PayloadTooLarge,
                415 => ErrorKind::UnsupportedMediaType,
                422 => ErrorKind::UnprocessableEntity,
                429 => ErrorKind::RateLimit,
                s if *s >= 500 => ErrorKind::InternalServer,
                _ => ErrorKind::OtherApi,
            },
            Error::Connection { .. } => ErrorKind::Connection,
            Error::Timeout { .. } => ErrorKind::Timeout,
            Error::Config(_) => ErrorKind::Config,
            Error::Io(_) => ErrorKind::Io,
            Error::InvalidInput(_) => ErrorKind::InvalidInput,
            Error::Decode { .. } => ErrorKind::Decode,
            Error::InvalidResponse(_) => ErrorKind::InvalidResponse,
        }
    }

    /// The HTTP status, when the API answered.
    pub fn status(&self) -> Option<u16> {
        match self {
            Error::Api { status, .. } => Some(*status),
            _ => None,
        }
    }

    /// The stable error code (e.g. `too_long`), when the API answered.
    pub fn code(&self) -> Option<&str> {
        match self {
            Error::Api { code, .. } => Some(code),
            _ => None,
        }
    }

    /// More about the error, when the API sent any.
    pub fn details(&self) -> Option<&Map<String, Value>> {
        match self {
            Error::Api { details, .. } => details.as_ref(),
            _ => None,
        }
    }

    /// The response headers, when the API answered.
    pub fn headers(&self) -> Option<&HeaderMap> {
        match self {
            Error::Api { headers, .. } => Some(headers),
            _ => None,
        }
    }

    /// The API answered with an error status.
    pub fn is_api(&self) -> bool {
        matches!(self, Error::Api { .. })
    }

    /// 400 Bad Request.
    pub fn is_bad_request(&self) -> bool {
        self.kind() == ErrorKind::BadRequest
    }

    /// 401: the API key is missing or wrong.
    pub fn is_authentication(&self) -> bool {
        self.kind() == ErrorKind::Authentication
    }

    /// 403 Forbidden.
    pub fn is_permission_denied(&self) -> bool {
        self.kind() == ErrorKind::PermissionDenied
    }

    /// 404 Not Found.
    pub fn is_not_found(&self) -> bool {
        self.kind() == ErrorKind::NotFound
    }

    /// 409 Conflict.
    pub fn is_conflict(&self) -> bool {
        self.kind() == ErrorKind::Conflict
    }

    /// 410 Gone.
    pub fn is_gone(&self) -> bool {
        self.kind() == ErrorKind::Gone
    }

    /// 413 Payload Too Large.
    pub fn is_payload_too_large(&self) -> bool {
        self.kind() == ErrorKind::PayloadTooLarge
    }

    /// 415 Unsupported Media Type.
    pub fn is_unsupported_media_type(&self) -> bool {
        self.kind() == ErrorKind::UnsupportedMediaType
    }

    /// 422: the request is invalid (e.g. too long for the network).
    pub fn is_unprocessable_entity(&self) -> bool {
        self.kind() == ErrorKind::UnprocessableEntity
    }

    /// 429: a posting limit (the daily limit, or another post on that account too close in time).
    /// Not retried: it won't clear in seconds.
    pub fn is_rate_limit(&self) -> bool {
        self.kind() == ErrorKind::RateLimit
    }

    /// 5xx.
    pub fn is_server_error(&self) -> bool {
        self.kind() == ErrorKind::InternalServer
    }

    /// No answer: a network failure or a timeout.
    pub fn is_connection(&self) -> bool {
        matches!(self, Error::Connection { .. } | Error::Timeout { .. })
    }

    /// No answer in time.
    pub fn is_timeout(&self) -> bool {
        matches!(self, Error::Timeout { .. })
    }

    /// Builds the error for an HTTP error status, from a body that may or may not be the usual JSON.
    pub(crate) fn from_response(status: u16, body: &[u8], headers: HeaderMap) -> Error {
        let text = String::from_utf8_lossy(body).into_owned();
        let mut code = "unknown".to_owned();
        let mut message = if text.is_empty() {
            format!("HTTP {status}")
        } else {
            text.clone()
        };
        let mut details = None;
        if let Ok(Value::Object(mut root)) = serde_json::from_slice::<Value>(body) {
            if let Some(Value::Object(mut e)) = root.remove("error") {
                if let Some(Value::String(c)) = e.remove("code") {
                    code = c;
                    if let Some(Value::String(m)) = e.remove("message") {
                        message = m;
                    }
                    if let Some(Value::Object(d)) = e.remove("details") {
                        details = Some(d);
                    }
                }
            }
        }
        Error::Api {
            status,
            code,
            message,
            details,
            headers: Box::new(headers),
        }
    }
}
