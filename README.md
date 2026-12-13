# SocialMCP Rust SDK

[![crates.io](https://img.shields.io/crates/v/socialmcp.svg)](https://crates.io/crates/socialmcp)
[![docs.rs](https://img.shields.io/docsrs/socialmcp)](https://docs.rs/socialmcp)
[![CI](https://github.com/socialmcp/socialmcp-rust/actions/workflows/ci.yml/badge.svg)](https://github.com/socialmcp/socialmcp-rust/actions/workflows/ci.yml)

Post and schedule to X (Twitter), LinkedIn and more from your code. Write the post once; [SocialMCP](https://getsocialmcp.com) checks it fits every network, threads it where it can, and puts it on your calendar, where you can see and edit it before it goes out.

- Async on Tokio, fully typed, one `Error` type
- rustls by default: no OpenSSL to install
- Safe retries: a post is never sent twice
- Large videos stream straight from disk

## Install

```bash
cargo add socialmcp
cargo add tokio --features macros,rt-multi-thread
cargo add futures # for TryStreamExt, to read posts().list_all()
```

## Get an API key

Sign up at [getsocialmcp.com](https://getsocialmcp.com) (start free, no card needed), connect your accounts, then create a key under [Settings → Developers](https://getsocialmcp.com/app/settings?section=developers).

```bash
export SOCIALMCP_API_KEY=smcp_...
```

## Post now

```rust
use socialmcp::{Client, Network, PostCreateParams};

#[tokio::main]
async fn main() -> socialmcp::Result<()> {
    let client = Client::new()?; // reads SOCIALMCP_API_KEY

    let post = client
        .posts()
        .create(
            PostCreateParams::new()
                .text("Shipped dark mode today 🌙")
                .networks([Network::X, Network::Linkedin]),
        )
        .await?;

    for t in &post.targets {
        println!("{}: {}", t.network, t.status);
    }
    Ok(())
}
```

Every params type works with chained setters, as above, or with struct update syntax:

```rust
let params = PostCreateParams {
    text: Some("Shipped dark mode today 🌙".into()),
    networks: Some(vec![Network::X, Network::Linkedin]),
    ..Default::default()
};
```

## Examples

### A thread

On X, Bluesky and Threads each part is its own post in a chain. On LinkedIn the parts are joined into one post (you can change that in settings).

```rust
client
    .posts()
    .create(PostCreateParams::new().parts([
        "We rebuilt our editor from scratch. Here is what we learned 🧵",
        "1. Start with the undo stack, not the toolbar.",
        "2. Measure typing latency on the slowest laptop you can find.",
    ]))
    .await?;
```

### Schedule it

```rust
use socialmcp::chrono::{TimeZone, Utc};

client
    .posts()
    .create(
        PostCreateParams::new()
            .text("Our Black Friday sale starts now")
            .scheduled_at(Utc.with_ymd_and_hms(2026, 11, 27, 9, 0, 0).unwrap()),
    )
    .await?;
```

### Put it in your next posting slot

Set the times you like to post once, and new posts fill the next free slot, like a queue.

```rust
use socialmcp::{PostingSlot, PostingTime, SetPostingTimesParams, Weekday};

client
    .posting_times()
    .set(SetPostingTimesParams {
        times: vec![PostingTime::new("09:00", Weekday::WEEKDAYS)],
        ..Default::default()
    })
    .await?;

let post = client
    .posts()
    .create(PostCreateParams::new().text("Tip of the day: …").posting_time(PostingSlot::Next))
    .await?;
println!("{}", post.scheduled_at);
```

### Images and videos

```rust
use socialmcp::{MediaCreateParams, Part, UploadOptions};

let image = client
    .media()
    .upload("screenshot.png", UploadOptions::new().alt("The new dashboard in dark mode"))
    .await?;
let video = client
    .media()
    .upload("demo.mp4", UploadOptions::new().alt("A 30-second tour")) // up to 1 GB, streamed from disk
    .await?;

client
    .posts()
    .create(PostCreateParams::new().parts([Part::new("Dark mode is here").media([image.id])]))
    .await?;

// Or from a link (Dropbox and Google Drive share links work too):
let from_link = client
    .media()
    .create(MediaCreateParams::new("https://example.com/launch.mp4"))
    .await?;
```

`media().upload` takes a file path; `media().upload_bytes` takes bytes you already have in memory.

### An X Article

A long-form post with a title, written in Markdown: headings, bold, lists, quotes, code blocks, tables and images. Articles go to X only, on accounts with X Premium.

```rust
use socialmcp::{Article, Network, UploadOptions};

let cover = client.media().upload("cover.png", UploadOptions::new()).await?;

client
    .posts()
    .create(
        PostCreateParams::new()
            .article(Article::new("How we cut our build time in half").cover(cover.id)) // cover is optional
            .text("## The problem\n\nOur CI took **22 minutes**.\n\n- Cache the dependencies\n- Split the test suite")
            .networks([Network::X]),
    )
    .await?;
```

To put an uploaded image in the body, give it a line of its own: `![What it shows](<media id> "Caption")`. `accounts().list()` says which X accounts can publish Articles (`account.x.allows_articles`).

### A different version for each network

```rust
use socialmcp::{Overrides, Part};

client
    .posts()
    .create(
        PostCreateParams::new()
            .text("v2.0 is out: faster sync, offline mode and a new API.")
            .overrides(Overrides {
                linkedin: Some(vec![Part::new(
                    "Today we released v2.0. Three things our customers asked for most: …",
                )]),
                ..Default::default()
            }),
    )
    .await?;
```

### List posts

```rust
use futures::TryStreamExt;
use socialmcp::{PostListParams, PostStatus};

// One page
let page = client
    .posts()
    .list(PostListParams::new().status([PostStatus::Scheduled]).limit(50))
    .await?;
println!("{} posts, next cursor {:?}", page.posts.len(), page.next_cursor);

// Every page, fetched as you go
let mut posts = client
    .posts()
    .list_all(PostListParams::new().status([PostStatus::Failed, PostStatus::Missed]));
while let Some(post) = posts.try_next().await? {
    client.posts().retry(&post.id).await?;
}

// Catch every post that published or failed since you last checked: the least recently changed
// come first, so keep the updated_at of the last one and pass it next time.
let mut last_checked = socialmcp::chrono::Utc::now() - socialmcp::chrono::Duration::hours(1);
let mut changed = client.posts().list_all(
    PostListParams::new()
        .updated_since(last_checked)
        .status([PostStatus::Published, PostStatus::Partial, PostStatus::Failed]),
);
while let Some(post) = changed.try_next().await? {
    println!("{} {}", post.status, post.id);
    last_checked = post.updated_at;
}
```

### Edit, cancel, delete

```rust
use socialmcp::PostUpdateParams;

client.posts().update(&post.id, PostUpdateParams::new().text("Fixed a typo")).await?;
client.posts().cancel(&post.id).await?;
client.posts().delete_from_networks(&post.id).await?; // also removes it from X, LinkedIn…
```

`posts().delete(id)` removes it from your calendar only.

### Accounts, networks and settings

```rust
use socialmcp::{Network, SettingsUpdate};

let accounts = client.accounts().list().await?;
let networks = client.networks().list().await?; // character limits, threads, images per post
let me = client.me().await?; // you, your plan and what you've used this month
client
    .settings()
    .update(SettingsUpdate { timezone: Some("Europe/Berlin".into()), ..Default::default() })
    .await?;

// A link that opens the dashboard to connect another account
let link = client.accounts().connect(Network::Linkedin).await?;
println!("{}", link.url);
```

## Errors

Every call returns `socialmcp::Result<T>`. When the API says no you get `Error::Api` with a stable `code` to branch on:

```rust
use socialmcp::Error;

match client.posts().create(PostCreateParams::new().text(long_text).networks([Network::X])).await {
    Ok(post) => println!("{}", post.id),
    Err(e) if e.is_rate_limit() => {
        // A posting limit: the daily limit, or another post on that account too close in time
    }
    Err(Error::Api { code, message, details, .. }) if code == "too_long" => {
        println!("{message} {details:?}"); // "Too long for X (312/280)." Some({"network": "x", …})
    }
    Err(e) => return Err(e),
}
```

`e.kind()` gives an `ErrorKind` to `match` on, and each has a helper:

| Status | `ErrorKind` | Helper |
|---|---|---|
| 400 | `BadRequest` | `is_bad_request()` |
| 401 | `Authentication` | `is_authentication()` |
| 403 | `PermissionDenied` | `is_permission_denied()` |
| 404 | `NotFound` | `is_not_found()` |
| 409 | `Conflict` | `is_conflict()` |
| 410 | `Gone` | `is_gone()` |
| 413 | `PayloadTooLarge` | `is_payload_too_large()` |
| 415 | `UnsupportedMediaType` | `is_unsupported_media_type()` |
| 422 | `UnprocessableEntity` | `is_unprocessable_entity()` |
| 429 | `RateLimit` | `is_rate_limit()` |
| 5xx | `InternalServer` | `is_server_error()` |
| no answer | `Connection`, `Timeout` | `is_connection()`, `is_timeout()` |

`Error::Api` also carries the HTTP `status` and the response `headers`.

Enum values this version doesn't know yet arrive as `Unknown(value)`, e.g. `Network::Unknown("youtube".into())`, and are sent back unchanged.

## Retries

Network errors, timeouts and 5xx answers are retried twice with backoff, honouring `Retry-After`. `posts().create` sends an idempotency key, so a retry never posts twice; set your own `idempotency_key` to make your own retries safe too. Posting limits (429) are not retried.

## Configuration

```rust
use std::time::Duration;

let client = socialmcp::Client::builder()
    .api_key("smcp_...") // default: SOCIALMCP_API_KEY
    .base_url("https://getsocialmcp.com/api/v1") // default: SOCIALMCP_BASE_URL, then this
    .timeout(Duration::from_secs(60)) // per attempt; must be more than zero
    .max_retries(2)
    .build()?;

// For one call
let page = client
    .with_timeout(Duration::from_secs(5))
    .with_max_retries(0)
    .posts()
    .list(Default::default())
    .await?;
```

The client is cheap to clone and `Send + Sync`: make one and share it. Bring your own `reqwest::Client` (for a proxy, say) with `.http_client(..)`.

TLS uses rustls. For the platform's native TLS instead:

```toml
socialmcp = { version = "0.1", default-features = false, features = ["native-tls"] }
```

Rust 1.85 or newer.

## Common questions

**Do I need my own X or LinkedIn developer app?**
No. You connect your accounts in [SocialMCP](https://getsocialmcp.com) once, with each network's normal sign-in, and the SDK posts to all of them with one SocialMCP API key. No developer accounts, app reviews or tokens to refresh.

**Which networks can I post to?**
X (Twitter), LinkedIn and Bluesky today, with more on the way. The API's networks list gives each one's character limit, thread support and images per post.

**What if a post is too long for one network?**
SocialMCP checks every part against each network's limits before it accepts the post, and the error says which network and part, and by how much. A post written in parts goes out as a thread where the network has threads, and as one post where it doesn't.

**Can I see or change a post before it goes out?**
Yes. Scheduled posts appear on your SocialMCP calendar, where you can edit, reschedule or cancel them, and the SDK can do the same from your code.

**Is it free?**
You can start free, no card needed. Paid plans are on the [pricing page](https://getsocialmcp.com/pricing).

**Can an AI agent post for me instead?**
Yes. Claude, ChatGPT, Cursor and other agents connect to the same account through the [SocialMCP MCP server](https://getsocialmcp.com/docs/mcp), so posts from your agent and from your code land on one calendar.

## Also available

[Node.js](https://github.com/socialmcp/socialmcp-node) · [Python](https://github.com/socialmcp/socialmcp-python) · [Go](https://github.com/socialmcp/socialmcp-go) · [PHP](https://github.com/socialmcp/socialmcp-php) · [Ruby](https://github.com/socialmcp/socialmcp-ruby) · [Java](https://github.com/socialmcp/socialmcp-java) · [.NET](https://github.com/socialmcp/socialmcp-dotnet) · [CLI](https://github.com/socialmcp/socialmcp-cli) · [n8n](https://github.com/socialmcp/n8n-nodes-socialmcp) · [Make](https://github.com/socialmcp/socialmcp-make) · [MCP server for AI agents](https://getsocialmcp.com/docs/mcp)

## Links

- [SocialMCP website](https://getsocialmcp.com)
- [API reference](https://getsocialmcp.com/docs/api)
- [Crate docs](https://docs.rs/socialmcp)
- [Changelog](CHANGELOG.md)

## License

MIT
