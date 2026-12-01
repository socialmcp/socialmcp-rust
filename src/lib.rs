//! The official Rust SDK for [SocialMCP](https://getsocialmcp.com): post and schedule to X,
//! LinkedIn and more from your code.
//!
//! Write the post once; SocialMCP checks it fits every network, threads it where it can, and puts
//! it on your calendar, where you can see and edit it before it goes out.
//!
//! ```no_run
//! use socialmcp::{Client, Network, PostCreateParams};
//!
//! #[tokio::main]
//! async fn main() -> socialmcp::Result<()> {
//!     let client = Client::new()?; // reads SOCIALMCP_API_KEY
//!
//!     let post = client
//!         .posts()
//!         .create(
//!             PostCreateParams::new()
//!                 .text("Shipped dark mode today 🌙")
//!                 .networks([Network::X, Network::Linkedin]),
//!         )
//!         .await?;
//!
//!     for target in &post.targets {
//!         println!("{}: {}", target.network, target.status);
//!     }
//!     Ok(())
//! }
//! ```
//!
//! - Every call is `async` (Tokio) and returns [`Result`] with one [`Error`] type.
//! - Network errors, timeouts and 5xx answers are retried with backoff. [`Posts::create`] sends
//!   an idempotency key, so a retry never posts twice. Posting limits (429) are not retried.
//! - [`Posts::list_all`] is a [`Stream`](futures::Stream) that fetches pages as you go.
//! - [`MediaResource::upload`] streams large videos from disk in parts.
//!
//! Get an API key under [Settings → Developers](https://getsocialmcp.com/app/settings?section=developers).
//! The API reference is at <https://getsocialmcp.com/docs/api>.
//!
//! # Features
//!
//! - `rustls` (default): TLS with rustls, no OpenSSL.
//! - `native-tls`: TLS with the platform's library instead. Use with `default-features = false`.
//!
//! [`Posts::create`]: resources::Posts::create
//! [`Posts::list_all`]: resources::Posts::list_all
//! [`MediaResource::upload`]: resources::MediaResource::upload

#![warn(missing_docs)]
#![cfg_attr(docsrs, feature(doc_cfg))]

mod client;
mod error;
pub mod resources;
pub mod types;

pub use client::{Client, ClientBuilder, DEFAULT_BASE_URL, VERSION};
pub use error::{Error, ErrorKind, Result};
pub use types::*;

/// Re-exported so you can build dates without adding `chrono` yourself.
pub use chrono;
