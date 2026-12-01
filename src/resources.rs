//! The API's resources. Reach them from the client: `client.posts()`, `client.media()`…

use std::collections::VecDeque;
use std::path::Path;
use std::time::Duration;

use bytes::Bytes;
use chrono::{DateTime, Utc};
use futures::stream::{self, BoxStream, StreamExt};
use reqwest::Method;
use serde::de::IgnoredAny;
use serde::Deserialize;
use serde_json::json;

use crate::client::{enc, Body, Client, Request};
use crate::error::{Error, Result};
use crate::types::{
    iso, Account, AccountUpdate, CreatedPost, DeletedPost, Link, Media, MediaCreateParams, Network,
    NetworkInfo, OpenPostingTime, Post, PostCreateParams, PostListParams, PostPage,
    PostUpdateParams, SetPostingTimesParams, SetPostingTimesResult, Settings, SettingsUpdate,
    Upload, UploadCreateParams, UploadOptions,
};

/// Images up to this size go straight to `POST /media`; anything larger goes through an upload link.
const IMAGE_LIMIT: u64 = 5 * 1024 * 1024;
/// Default timeout for each video part (up to 16 MB) and for completing the upload: slow uplinks
/// need minutes.
const PART_TIMEOUT: Duration = Duration::from_secs(10 * 60);

macro_rules! resource {
    ($(#[$meta:meta])* $name:ident) => {
        $(#[$meta])*
        #[derive(Debug, Clone, Copy)]
        pub struct $name<'c> {
            client: &'c Client,
        }

        impl<'c> $name<'c> {
            pub(crate) fn new(client: &'c Client) -> Self {
                Self { client }
            }
        }
    };
}

resource! {
    /// Networks you can post to. From [`Client::networks`].
    Networks
}
resource! {
    /// Your posting settings. From [`Client::settings`].
    SettingsResource
}
resource! {
    /// Your connected social accounts. From [`Client::accounts`].
    Accounts
}
resource! {
    /// Your posting slots. From [`Client::posting_times`].
    PostingTimes
}
resource! {
    /// Links that open the dashboard signed in. From [`Client::login_links`].
    LoginLinks
}
resource! {
    /// Posts. From [`Client::posts`].
    Posts
}
resource! {
    /// Images and videos. From [`Client::media`].
    MediaResource
}
resource! {
    /// Raw upload links. From [`Client::uploads`].
    Uploads
}

impl Networks<'_> {
    /// Networks you can post to, with their character and image limits.
    pub async fn list(&self) -> Result<Vec<NetworkInfo>> {
        #[derive(Deserialize)]
        struct R {
            networks: Vec<NetworkInfo>,
        }
        let r: R = self
            .client
            .send(Request::new(Method::GET, "/networks"))
            .await?;
        Ok(r.networks)
    }
}

impl SettingsResource<'_> {
    /// Your posting settings.
    pub async fn get(&self) -> Result<Settings> {
        self.client
            .send(Request::new(Method::GET, "/settings"))
            .await
    }

    /// Change posting settings. Only the fields you set change.
    pub async fn update(&self, patch: SettingsUpdate) -> Result<Settings> {
        self.client
            .send(Request::new(Method::PATCH, "/settings").json(&patch)?)
            .await
    }
}

impl Accounts<'_> {
    /// Your connected social accounts.
    pub async fn list(&self) -> Result<Vec<Account>> {
        #[derive(Deserialize)]
        struct R {
            accounts: Vec<Account>,
        }
        let r: R = self
            .client
            .send(Request::new(Method::GET, "/accounts"))
            .await?;
        Ok(r.accounts)
    }

    /// Change an account's settings.
    pub async fn update(&self, id: &str, patch: AccountUpdate) -> Result<Account> {
        self.client
            .send(Request::new(Method::PATCH, format!("/accounts/{}", enc(id))).json(&patch)?)
            .await
    }

    /// A single-use link (10 minutes) that opens the dashboard to connect an account on this network.
    pub async fn connect(&self, network: Network) -> Result<Link> {
        self.client
            .send(
                Request::new(Method::POST, "/accounts/connect")
                    .json(&json!({ "network": network }))?,
            )
            .await
    }
}

impl PostingTimes<'_> {
    /// Set your posting slots on some accounts (every connected account when `accounts` is `None`).
    /// An empty list turns them off.
    ///
    /// ```no_run
    /// # async fn run(client: socialmcp::Client) -> socialmcp::Result<()> {
    /// use socialmcp::{PostingTime, SetPostingTimesParams, Weekday};
    ///
    /// client
    ///     .posting_times()
    ///     .set(SetPostingTimesParams {
    ///         times: vec![PostingTime::new("09:00", Weekday::WEEKDAYS)],
    ///         ..Default::default()
    ///     })
    ///     .await?;
    /// # Ok(()) }
    /// ```
    pub async fn set(&self, params: SetPostingTimesParams) -> Result<SetPostingTimesResult> {
        self.client
            .send(Request::new(Method::PUT, "/posting-times").json(&params)?)
            .await
    }

    /// Upcoming posting slots with no post yet, each with the accounts it is open on. Up to about
    /// two months at a time.
    pub async fn open(
        &self,
        from: impl Into<DateTime<Utc>>,
        to: impl Into<DateTime<Utc>>,
    ) -> Result<Vec<OpenPostingTime>> {
        #[derive(Deserialize)]
        struct R {
            open: Vec<OpenPostingTime>,
        }
        let req = Request::new(Method::GET, "/posting-times/open")
            .query("from", Some(iso(&from.into())))
            .query("to", Some(iso(&to.into())));
        let r: R = self.client.send(req).await?;
        Ok(r.open)
    }

    /// The next open slot of each account, as [`PostingSlot::Next`](crate::PostingSlot::Next)
    /// would use them. `units`: thread parts, on networks that take threads (default 1). Nothing is
    /// saved.
    pub async fn next<S: AsRef<str>>(
        &self,
        accounts: &[S],
        units: Option<u32>,
    ) -> Result<Vec<OpenPostingTime>> {
        #[derive(Deserialize)]
        struct R {
            next: Vec<OpenPostingTime>,
        }
        let joined = accounts
            .iter()
            .map(AsRef::as_ref)
            .collect::<Vec<_>>()
            .join(",");
        let req = Request::new(Method::GET, "/posting-times/next")
            .query("accounts", Some(joined))
            .query("units", units);
        let r: R = self.client.send(req).await?;
        Ok(r.next)
    }
}

impl LoginLinks<'_> {
    /// A single-use link (10 minutes) that opens the dashboard already signed in. `path`: `/app`,
    /// `/app?post={id}` or `/app/settings`.
    pub async fn create(&self, path: Option<&str>) -> Result<Link> {
        let body = match path {
            Some(p) => json!({ "path": p }),
            None => json!({}),
        };
        self.client
            .send(Request::new(Method::POST, "/login-links").json(&body)?)
            .await
    }
}

impl Posts<'_> {
    /// Post now, schedule, or put the post in your next posting slot. Length and limits are
    /// checked for every network before it's accepted.
    ///
    /// Safe to retry: when you don't pass an idempotency key, one is generated and sent on every
    /// retry of this call, so a post never goes out twice.
    ///
    /// ```no_run
    /// # async fn run(client: socialmcp::Client) -> socialmcp::Result<()> {
    /// use socialmcp::{Network, PostCreateParams, PostingSlot};
    ///
    /// let post = client
    ///     .posts()
    ///     .create(
    ///         PostCreateParams::new()
    ///             .text("Tip of the day: ship small")
    ///             .networks([Network::X, Network::Linkedin])
    ///             .posting_time(PostingSlot::Next),
    ///     )
    ///     .await?;
    /// println!("{} at {}", post.id, post.scheduled_at);
    /// # Ok(()) }
    /// ```
    pub async fn create(&self, mut params: PostCreateParams) -> Result<CreatedPost> {
        if params.idempotency_key.is_none() {
            params.idempotency_key = Some(uuid::Uuid::new_v4().to_string());
        }
        self.client
            .send(Request::new(Method::POST, "/posts").json(&params)?)
            .await
    }

    /// One page of posts. Newest first; with `from` (a calendar range), earliest first.
    pub async fn list(&self, params: PostListParams) -> Result<PostPage> {
        let status = (!params.status.is_empty()).then(|| {
            params
                .status
                .iter()
                .map(|s| s.as_str())
                .collect::<Vec<_>>()
                .join(",")
        });
        let req = Request::new(Method::GET, "/posts")
            .query("from", params.from.as_ref().map(iso))
            .query("to", params.to.as_ref().map(iso))
            .query("status", status)
            .query("limit", params.limit)
            .query("updatedSince", params.updated_since.as_ref().map(iso))
            .query("cursor", params.cursor);
        self.client.send(req).await
    }

    /// Every post matching `params`, fetching pages as you go.
    ///
    /// ```no_run
    /// # async fn run(client: socialmcp::Client) -> socialmcp::Result<()> {
    /// use futures::TryStreamExt;
    /// use socialmcp::{PostListParams, PostStatus};
    ///
    /// let mut posts = client.posts().list_all(PostListParams::new().status([PostStatus::Failed]));
    /// while let Some(post) = posts.try_next().await? {
    ///     println!("{}", post.id);
    /// }
    /// # Ok(()) }
    /// ```
    pub fn list_all(&self, params: PostListParams) -> BoxStream<'static, Result<Post>> {
        struct State {
            client: Client,
            params: PostListParams,
            buffer: VecDeque<Post>,
            /// The cursor of the next page to fetch; `None` once the last page is in.
            next: Option<Option<String>>,
        }
        let state = State {
            client: self.client.clone(),
            next: Some(params.cursor.clone()),
            params,
            buffer: VecDeque::new(),
        };
        stream::try_unfold(state, |mut s| async move {
            loop {
                if let Some(post) = s.buffer.pop_front() {
                    return Ok(Some((post, s)));
                }
                let Some(cursor) = s.next.take() else {
                    return Ok(None);
                };
                let page = s
                    .client
                    .posts()
                    .list(PostListParams {
                        cursor,
                        ..s.params.clone()
                    })
                    .await?;
                s.buffer.extend(page.posts);
                // No cursor, or an empty one, means this was the last page.
                s.next = page.next_cursor.filter(|c| !c.is_empty()).map(Some);
            }
        })
        .boxed()
    }

    /// A post and its result on each network.
    pub async fn get(&self, id: &str) -> Result<Post> {
        self.client
            .send(Request::new(Method::GET, format!("/posts/{}", enc(id))))
            .await
    }

    /// Edit or reschedule a post that hasn't gone out.
    pub async fn update(&self, id: &str, patch: PostUpdateParams) -> Result<Post> {
        self.client
            .send(Request::new(Method::PATCH, format!("/posts/{}", enc(id))).json(&patch)?)
            .await
    }

    /// Remove a post from your calendar. What already went out stays on the networks; use
    /// [`delete_from_networks`](Self::delete_from_networks) to remove that too.
    pub async fn delete(&self, id: &str) -> Result<DeletedPost> {
        self.client
            .send(Request::new(Method::DELETE, format!("/posts/{}", enc(id))))
            .await
    }

    /// Remove a post from your calendar and delete what already went out from X, LinkedIn…
    /// `still_live` in the result lists any copy that couldn't be deleted.
    pub async fn delete_from_networks(&self, id: &str) -> Result<DeletedPost> {
        self.client
            .send(
                Request::new(Method::DELETE, format!("/posts/{}", enc(id)))
                    .query("fromNetworks", Some("true")),
            )
            .await
    }

    /// Cancel what hasn't gone out yet.
    pub async fn cancel(&self, id: &str) -> Result<Post> {
        self.client
            .send(Request::new(
                Method::POST,
                format!("/posts/{}/cancel", enc(id)),
            ))
            .await
    }

    /// Post failed or missed networks now.
    pub async fn retry(&self, id: &str) -> Result<Post> {
        self.client
            .send(Request::new(
                Method::POST,
                format!("/posts/{}/retry", enc(id)),
            ))
            .await
    }
}

impl Uploads<'_> {
    /// Start an upload. Most people want [`MediaResource::upload`], which does the whole thing.
    pub async fn create(&self, params: UploadCreateParams) -> Result<Upload> {
        self.client
            .send(Request::new(Method::POST, "/uploads").json(&params)?)
            .await
    }
}

/// The content type to send: the one given, unless it's empty or generic, else from the name.
fn content_type_for(given: Option<&str>, name: &str) -> String {
    match given.map(str::trim) {
        Some(t)
            if !t.is_empty()
                && !t.eq_ignore_ascii_case("application/octet-stream")
                && !t.eq_ignore_ascii_case("binary/octet-stream") =>
        {
            t.to_owned()
        }
        _ => type_from_name(name).to_owned(),
    }
}

fn empty_file(name: &str) -> Error {
    Error::InvalidInput(format!(
        "{name} is empty (0 bytes): there is nothing to upload"
    ))
}

fn type_from_name(name: &str) -> &'static str {
    let ext = name
        .rsplit_once('.')
        .map(|(_, e)| e.to_ascii_lowercase())
        .unwrap_or_default();
    match ext.as_str() {
        "jpg" | "jpeg" => "image/jpeg",
        "png" => "image/png",
        "webp" => "image/webp",
        "gif" => "image/gif",
        "mp4" | "m4v" => "video/mp4",
        "mov" => "video/quicktime",
        _ => "application/octet-stream",
    }
}

impl MediaResource<'_> {
    /// Add an image or video from a public https link (Dropbox and Google Drive share links work
    /// too).
    pub async fn create(&self, params: MediaCreateParams) -> Result<Media> {
        self.client
            .send(Request::new(Method::POST, "/media").json(&params)?)
            .await
    }

    /// Upload an image (JPG, PNG, WebP, GIF up to 5 MB) or a video (MP4 or MOV up to 1 GB) from
    /// disk and get its media id for a post. Videos and anything over 5 MB are streamed from disk
    /// in parts, so large files never sit in memory; a failed part is sent again.
    ///
    /// ```no_run
    /// # async fn run(client: socialmcp::Client) -> socialmcp::Result<()> {
    /// use socialmcp::{Part, PostCreateParams, UploadOptions};
    ///
    /// let video = client
    ///     .media()
    ///     .upload("demo.mp4", UploadOptions::new().alt("A 30-second demo of dark mode"))
    ///     .await?;
    /// client
    ///     .posts()
    ///     .create(PostCreateParams::new().parts([Part::new("Dark mode is here").media([video.id])]))
    ///     .await?;
    /// # Ok(()) }
    /// ```
    pub async fn upload(&self, path: impl AsRef<Path>, opts: UploadOptions) -> Result<Media> {
        let path = path.as_ref();
        let size = tokio::fs::metadata(path).await?.len();
        let name = opts.filename.clone().unwrap_or_else(|| {
            path.file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_else(|| "file".to_owned())
        });
        if size == 0 {
            return Err(empty_file(&name));
        }
        let content_type = content_type_for(opts.content_type.as_deref(), &name);
        if !content_type.starts_with("video/") && size <= IMAGE_LIMIT {
            let bytes = Bytes::from(tokio::fs::read(path).await?);
            return self.send_image(bytes, name, content_type, &opts).await;
        }
        let owned = path.to_path_buf();
        self.send_in_parts(size, &opts, |offset, len| Body::File {
            path: owned.clone(),
            offset,
            len,
        })
        .await
    }

    /// Like [`upload`](Self::upload), from bytes in memory. Set
    /// [`filename`](UploadOptions::filename) or [`content_type`](UploadOptions::content_type) so
    /// the type is known.
    pub async fn upload_bytes(
        &self,
        bytes: impl Into<Bytes>,
        opts: UploadOptions,
    ) -> Result<Media> {
        let bytes = bytes.into();
        let name = opts.filename.clone().unwrap_or_else(|| "file".to_owned());
        let size = bytes.len() as u64;
        if size == 0 {
            return Err(empty_file(&name));
        }
        let content_type = content_type_for(opts.content_type.as_deref(), &name);
        if !content_type.starts_with("video/") && size <= IMAGE_LIMIT {
            return self.send_image(bytes, name, content_type, &opts).await;
        }
        self.send_in_parts(size, &opts, |offset, len| {
            Body::Bytes(bytes.slice(offset as usize..(offset + len) as usize))
        })
        .await
    }

    async fn send_image(
        &self,
        file: Bytes,
        filename: String,
        content_type: String,
        opts: &UploadOptions,
    ) -> Result<Media> {
        let body = Body::Multipart {
            file,
            filename,
            content_type,
            alt: opts.alt.clone(),
        };
        let client = match opts.timeout {
            Some(t) => self.client.with_timeout(t),
            None => self.client.clone(),
        };
        client
            .send(Request::new(Method::POST, "/media").body(body))
            .await
    }

    async fn send_in_parts(
        &self,
        size: u64,
        opts: &UploadOptions,
        part: impl Fn(u64, u64) -> Body,
    ) -> Result<Media> {
        let client = match opts.timeout {
            Some(t) => self.client.with_timeout(t),
            None => self.client.clone(),
        };
        let up = client
            .uploads()
            .create(UploadCreateParams {
                size,
                alt: opts.alt.clone(),
            })
            .await?;
        // Sending a part takes as long as the connection needs: unless a timeout was set for this
        // upload, each part (and complete, which puts the video together) gets 10 minutes, or the
        // client's timeout if longer.
        let client = match opts.timeout {
            Some(_) => client,
            None => client.with_timeout(client.timeout().max(PART_TIMEOUT)),
        };
        // Check the link fits the file before sending anything: every part partSize bytes, the
        // last one smaller.
        let expected = size
            .checked_div(up.part_size)
            .map(|full| full + u64::from(size % up.part_size != 0));
        if up.size != size || expected != Some(up.parts) {
            return Err(Error::InvalidResponse(format!(
                "the upload link wants {} parts of {} bytes for {} bytes, but the file is {size} bytes{}",
                up.parts,
                up.part_size,
                up.size,
                expected.map(|n| format!(" ({n} parts)")).unwrap_or_default()
            )));
        }
        let base = up.upload_url.trim_end_matches('/');
        for n in 1..=up.parts {
            let offset = (n - 1) * up.part_size;
            let len = up.part_size.min(size.saturating_sub(offset));
            let _: IgnoredAny = client
                .send(
                    Request::link(Method::PUT, format!("{base}/parts/{n}")).body(part(offset, len)),
                )
                .await?;
        }
        client
            .send(Request::link(Method::POST, format!("{base}/complete")))
            .await
    }
}
