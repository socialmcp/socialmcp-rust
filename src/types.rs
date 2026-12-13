//! Request and response types for the SocialMCP REST API.
//!
//! Field names are snake_case in Rust and camelCase on the wire. Responses tolerate fields this
//! version doesn't know: most response types keep them in `extra`. Enums fall back to
//! `Unknown(value)`, which keeps the value as the API sent it and sends it back unchanged.

use std::collections::HashMap;
use std::fmt;

use chrono::{DateTime, SecondsFormat, Utc};
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use serde_json::{Map, Value};

/// Extra fields in a response that this version of the SDK has no field for.
pub type Extra = Map<String, Value>;

macro_rules! string_enum {
    (
        $(#[$meta:meta])*
        $name:ident { $( $(#[$vmeta:meta])* $variant:ident = $s:literal ),+ $(,)? }
    ) => {
        $(#[$meta])*
        #[derive(Debug, Clone, PartialEq, Eq, Hash)]
        #[non_exhaustive]
        pub enum $name {
            $( $(#[$vmeta])* $variant, )+
            /// A value this version of the SDK doesn't know yet, as the API sent it. It is sent back
            /// unchanged.
            Unknown(String),
        }

        impl $name {
            /// The value as it is sent on the wire.
            pub fn as_str(&self) -> &str {
                match self {
                    $( Self::$variant => $s, )+
                    Self::Unknown(s) => s,
                }
            }
        }

        impl fmt::Display for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str(self.as_str())
            }
        }

        impl Serialize for $name {
            fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
                s.serialize_str(self.as_str())
            }
        }

        impl<'de> Deserialize<'de> for $name {
            fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
                let s = String::deserialize(d)?;
                Ok(match s.as_str() {
                    $( $s => Self::$variant, )+
                    _ => Self::Unknown(s),
                })
            }
        }
    };
}

string_enum! {
    /// A social network.
    Network {
        /// X (Twitter).
        X = "x",
        /// LinkedIn (your personal profile).
        Linkedin = "linkedin",
        /// Bluesky.
        Bluesky = "bluesky",
        /// Facebook.
        Facebook = "facebook",
        /// Instagram.
        Instagram = "instagram",
        /// Threads.
        Threads = "threads",
        /// TikTok.
        Tiktok = "tiktok",
    }
}

string_enum! {
    /// A day of the week, for posting slots.
    Weekday {
        /// Monday.
        Mon = "mon",
        /// Tuesday.
        Tue = "tue",
        /// Wednesday.
        Wed = "wed",
        /// Thursday.
        Thu = "thu",
        /// Friday.
        Fri = "fri",
        /// Saturday.
        Sat = "sat",
        /// Sunday.
        Sun = "sun",
    }
}

impl Weekday {
    /// Monday to Friday.
    pub const WEEKDAYS: [Weekday; 5] = [Self::Mon, Self::Tue, Self::Wed, Self::Thu, Self::Fri];
    /// Every day of the week.
    pub const ALL: [Weekday; 7] = [
        Self::Mon,
        Self::Tue,
        Self::Wed,
        Self::Thu,
        Self::Fri,
        Self::Sat,
        Self::Sun,
    ];
}

string_enum! {
    /// Where a post is in its life.
    PostStatus {
        /// Waiting for its time.
        Scheduled = "scheduled",
        /// Going out now.
        Publishing = "publishing",
        /// Out on every network.
        Published = "published",
        /// Out on some networks, failed on others.
        Partial = "partial",
        /// Failed everywhere.
        Failed = "failed",
        /// Its time passed while it couldn't go out.
        Missed = "missed",
        /// Canceled before it went out.
        Canceled = "canceled",
    }
}

string_enum! {
    /// A single post, a thread of several parts, or an X Article.
    PostKind {
        /// One part.
        Post = "post",
        /// Several parts posted as a chain.
        Thread = "thread",
        /// An X Article: a long-form post with a title.
        Article = "article",
    }
}

string_enum! {
    /// Where a post stands on one network.
    TargetStatus {
        /// Not sent yet.
        Pending = "pending",
        /// Being sent.
        Publishing = "publishing",
        /// Live on the network.
        Published = "published",
        /// The network refused it.
        Failed = "failed",
        /// Its time passed while it couldn't go out.
        Missed = "missed",
        /// Canceled before it went out.
        Canceled = "canceled",
    }
}

string_enum! {
    /// How a post was made.
    CreatedVia {
        /// By an AI agent through the MCP server.
        Mcp = "mcp",
        /// Through the REST API (this SDK).
        Api = "api",
        /// With the SocialMCP CLI.
        Cli = "cli",
        /// From the SocialMCP n8n node.
        N8n = "n8n",
        /// From the SocialMCP Make app.
        Make = "make",
        /// In the dashboard.
        Dashboard = "dashboard",
    }
}

string_enum! {
    /// The state of a connected account.
    AccountStatus {
        /// Connected and working.
        Active = "active",
        /// Its sign-in expires soon.
        Expiring = "expiring",
        /// Its sign-in expired: connect it again.
        Expired = "expired",
        /// Access was revoked on the network.
        Revoked = "revoked",
        /// Something is wrong with it.
        Error = "error",
        /// Disconnected.
        Disconnected = "disconnected",
    }
}

string_enum! {
    /// Whether posts over 280 characters are allowed on X.
    XLongPosts {
        /// Follow the X subscription detected when the account was connected.
        Auto = "auto",
        /// Allow long posts.
        On = "on",
        /// Keep posts to 280 characters.
        Off = "off",
    }
}

string_enum! {
    /// How late a delayed post may still go out.
    LatePolicy {
        /// Up to 30 minutes late.
        ThirtyMinutes = "30m",
        /// Up to 2 hours late.
        TwoHours = "2h",
        /// Up to 6 hours late.
        SixHours = "6h",
        /// However late.
        Always = "always",
        /// Never post late: ask instead.
        Ask = "ask",
    }
}

string_enum! {
    /// What LinkedIn (which has no threads) does with a thread.
    LinkedinThreads {
        /// Combine the parts into one post.
        Combine = "combine",
        /// Post the first part only.
        First = "first",
    }
}

string_enum! {
    /// Whether posts made by agents wait for approval.
    ApprovalMode {
        /// Posts go out without approval.
        Auto = "auto",
        /// Posts made by agents wait for approval in the dashboard.
        AskFirst = "ask_first",
    }
}

string_enum! {
    /// Who can see a TikTok post.
    TikTokPrivacy {
        /// Everyone.
        PublicToEveryone = "PUBLIC_TO_EVERYONE",
        /// Friends who follow each other.
        MutualFollowFriends = "MUTUAL_FOLLOW_FRIENDS",
        /// Your followers.
        FollowerOfCreator = "FOLLOWER_OF_CREATOR",
        /// Only you.
        SelfOnly = "SELF_ONLY",
    }
}

string_enum! {
    /// A user's role.
    Role {
        /// A customer.
        User = "user",
        /// A SocialMCP admin.
        Admin = "admin",
    }
}

/// Serializes dates as ISO 8601 with milliseconds, e.g. `2030-01-01T09:00:00.000Z`.
pub(crate) fn iso(d: &DateTime<Utc>) -> String {
    d.to_rfc3339_opts(SecondsFormat::Millis, true)
}

fn ser_opt_date<S: Serializer>(d: &Option<DateTime<Utc>>, s: S) -> Result<S::Ok, S::Error> {
    match d {
        Some(d) => s.serialize_str(&iso(d)),
        None => s.serialize_none(),
    }
}

/// A network you can post to, with its limits.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct NetworkInfo {
    /// The network.
    pub id: Network,
    /// Its display name.
    pub name: String,
    /// Characters per post (per part in a thread).
    pub character_limit: u32,
    /// Takes threads: several parts posted as a chain.
    pub threads: bool,
    /// Images per post (per part in a thread).
    pub max_images: u32,
    /// Takes a PDF document in a post (LinkedIn shows it as a carousel).
    #[serde(default)]
    pub documents: bool,
    /// Has Articles: long-form posts with a title, written in Markdown (X, for accounts with an X
    /// subscription).
    #[serde(default)]
    pub articles: bool,
    /// Fields this version doesn't know yet.
    #[serde(flatten)]
    pub extra: Extra,
}

/// Your posting settings.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct Settings {
    /// e.g. `Europe/London`.
    pub timezone: String,
    /// e.g. `en`.
    pub locale: String,
    /// How late a delayed post may still go out.
    pub late_policy: LatePolicy,
    /// What LinkedIn does with a thread.
    pub linkedin_threads: LinkedinThreads,
    /// Where posts go when no network is named; `None` means every connected account.
    pub default_networks: Option<Vec<Network>>,
    /// Whether posts made by agents wait for approval.
    pub approval_mode: ApprovalMode,
    /// Fields this version doesn't know yet.
    #[serde(flatten)]
    pub extra: Extra,
}

/// A change to your settings. Only the fields you set change.
///
/// ```
/// use socialmcp::{LatePolicy, SettingsUpdate};
///
/// let patch = SettingsUpdate {
///     timezone: Some("Europe/Berlin".into()),
///     late_policy: Some(LatePolicy::TwoHours),
///     ..Default::default()
/// };
/// ```
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SettingsUpdate {
    /// e.g. `Europe/London`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub timezone: Option<String>,
    /// e.g. `en`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub locale: Option<String>,
    /// How late a delayed post may still go out.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub late_policy: Option<LatePolicy>,
    /// What LinkedIn does with a thread.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub linkedin_threads: Option<LinkedinThreads>,
    /// `Some(None)` posts to every connected account when no network is named.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub default_networks: Option<Option<Vec<Network>>>,
    /// Whether posts made by agents wait for approval.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub approval_mode: Option<ApprovalMode>,
}

/// A posting slot: a time of day (24-hour, in your timezone) on some days of the week.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PostingTime {
    /// e.g. `09:00`.
    pub time: String,
    /// The days it applies to.
    pub days: Vec<Weekday>,
}

impl PostingTime {
    /// A posting slot at `time` (e.g. `"09:00"`) on `days`.
    pub fn new(time: impl Into<String>, days: impl IntoIterator<Item = Weekday>) -> Self {
        Self {
            time: time.into(),
            days: days.into_iter().collect(),
        }
    }
}

/// X-specific details of an account.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct XAccountInfo {
    /// The X subscription detected when the account was connected.
    pub subscription: Option<String>,
    /// Whether posts over 280 characters are allowed.
    pub long_posts: XLongPosts,
    /// Whether X allows this account long posts, if known.
    pub allows_long_posts: Option<bool>,
    /// Whether the account can publish X Articles (it has an X subscription).
    #[serde(default)]
    pub allows_articles: bool,
}

/// A connected social account.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct Account {
    /// Its id, for `accounts` in [`PostCreateParams`].
    pub id: String,
    /// The network.
    pub network: Network,
    /// The handle on the network.
    pub username: Option<String>,
    /// The display name on the network.
    pub display_name: Option<String>,
    /// Profile picture.
    pub avatar_url: Option<String>,
    /// Whether it's working.
    pub status: AccountStatus,
    /// When its sign-in expires.
    pub token_expires_at: Option<DateTime<Utc>>,
    /// When it was connected.
    pub connected_at: DateTime<Utc>,
    /// X-specific details (X accounts only).
    pub x: Option<XAccountInfo>,
    /// When you usually post here. `None`: not set up yet; empty: none.
    pub posting_times: Option<Vec<PostingTime>>,
    /// Fields this version doesn't know yet.
    #[serde(flatten)]
    pub extra: Extra,
}

/// A change to an account's settings.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AccountUpdate {
    /// Allow posts over 280 characters on X.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub x_long_posts: Option<XLongPosts>,
}

/// A single-use link that expires soon.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct Link {
    /// Open it in a browser.
    pub url: String,
    /// When it stops working.
    pub expires_at: DateTime<Utc>,
}

/// An open posting slot and the accounts it is open on.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct OpenPostingTime {
    /// The posting slot.
    pub at: DateTime<Utc>,
    /// Accounts with nothing in this slot yet.
    pub account_ids: Vec<String>,
}

/// What [`PostingTimes::set`](crate::resources::PostingTimes::set) takes.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SetPostingTimesParams {
    /// The posting slots. Empty turns them off.
    pub times: Vec<PostingTime>,
    /// Account ids. `None`: every connected account.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub accounts: Option<Vec<String>>,
}

/// What [`PostingTimes::set`](crate::resources::PostingTimes::set) returns.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct SetPostingTimesResult {
    /// The accounts with their new posting slots.
    pub accounts: Vec<Account>,
    /// Upcoming posts moved to another slot.
    pub moved: u32,
    /// Posts left with no slot that keep their time.
    pub kept: u32,
}

/// Makes a part an X Article: a long-form post with a title, for X accounts with an X subscription.
///
/// The part's text is the body in Markdown: `#` and `##` headings, `**bold**`, `*italic*`,
/// `~~strikethrough~~`, links, lists, `>` quotes, `---` dividers, code blocks, tables,
/// `$$ LaTeX $$`, an uploaded image as `![description](mediaId "caption")` on its own line, and a
/// link to a post on X on its own line to embed it. An Article is a single part. Other networks
/// have no Articles: leave them out, or give them their own version in [`Overrides`].
///
/// ```
/// use socialmcp::Article;
///
/// let article = Article::new("How we cut our build time in half").cover("med_cover");
/// assert_eq!(article.cover.as_deref(), Some("med_cover"));
/// ```
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Article {
    /// Up to 300 characters.
    pub title: String,
    /// The cover image: a media id from
    /// [`Media::upload`](crate::resources::MediaResource::upload) or
    /// [`Media::create`](crate::resources::MediaResource::create).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cover: Option<String>,
}

impl Article {
    /// An Article with this title.
    pub fn new(title: impl Into<String>) -> Self {
        Self {
            title: title.into(),
            cover: None,
        }
    }

    /// Its cover image, by media id.
    pub fn cover(mut self, media_id: impl Into<String>) -> Self {
        self.cover = Some(media_id.into());
        self
    }
}

/// One post in a thread (or the whole post, when it has one part).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Part {
    /// The text. For an Article, its body in Markdown.
    pub text: String,
    /// Media ids from [`Media::upload`](crate::resources::MediaResource::upload) or
    /// [`Media::create`](crate::resources::MediaResource::create): images, or one video. For an
    /// Article this is worked out for you: its cover and the images in its text.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub media_ids: Vec<String>,
    /// Publish this part as an X Article with this title.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub article: Option<Article>,
}

impl Part {
    /// A part with this text.
    pub fn new(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            media_ids: Vec::new(),
            article: None,
        }
    }

    /// Publish this part as an X Article with this title (the text is its body in Markdown).
    pub fn article(mut self, article: Article) -> Self {
        self.article = Some(article);
        self
    }

    /// Attach images or a video by media id.
    pub fn media<I, S>(mut self, ids: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        self.media_ids.extend(ids.into_iter().map(Into::into));
        self
    }
}

impl From<&str> for Part {
    fn from(text: &str) -> Self {
        Part::new(text)
    }
}

impl From<String> for Part {
    fn from(text: String) -> Self {
        Part::new(text)
    }
}

/// TikTok options for one account.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TikTokOptions {
    /// Who can see the post.
    pub privacy: TikTokPrivacy,
    /// Allow comments.
    pub allow_comment: bool,
    /// Allow duets.
    pub allow_duet: bool,
    /// Allow stitches.
    pub allow_stitch: bool,
    /// Promotes your own brand.
    pub own_brand: bool,
    /// Paid partnership.
    pub branded_content: bool,
    /// Made with AI.
    pub ai_generated: bool,
    /// You agree to TikTok's music usage confirmation. Must be `true`.
    pub consent: bool,
}

/// A network's own version of the post. LinkedIn takes a single part. Bluesky uses the main text.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Overrides {
    /// The version for X.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub x: Option<Vec<Part>>,
    /// The version for LinkedIn (one part).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub linkedin: Option<Vec<Part>>,
    /// The version for Facebook.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub facebook: Option<Vec<Part>>,
    /// The version for Instagram.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub instagram: Option<Vec<Part>>,
    /// The version for Threads.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub threads: Option<Vec<Part>>,
    /// The version for TikTok.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tiktok: Option<Vec<Part>>,
}

/// Which posting slot a post goes in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PostingSlot {
    /// Each account's next open posting slot.
    Next,
    /// One open slot, e.g. from [`PostingTimes::open`](crate::resources::PostingTimes::open).
    At(DateTime<Utc>),
}

impl From<DateTime<Utc>> for PostingSlot {
    fn from(d: DateTime<Utc>) -> Self {
        PostingSlot::At(d)
    }
}

impl Serialize for PostingSlot {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        match self {
            PostingSlot::Next => s.serialize_str("next"),
            PostingSlot::At(d) => s.serialize_str(&iso(d)),
        }
    }
}

/// What [`Posts::create`](crate::resources::Posts::create) takes.
///
/// Build it with chained setters, or with struct update syntax:
///
/// ```
/// use socialmcp::{Network, PostCreateParams};
///
/// let a = PostCreateParams::new().text("Shipped dark mode today").networks([Network::X]);
///
/// let b = PostCreateParams {
///     text: Some("Shipped dark mode today".into()),
///     networks: Some(vec![Network::X]),
///     ..Default::default()
/// };
/// assert_eq!(a, b);
/// ```
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PostCreateParams {
    /// Shorthand for a single-part post.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    /// With `text`: publish it as an X Article with this title (the text is its body in Markdown).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub article: Option<Article>,
    /// One item per post in a thread, on networks that take threads.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub parts: Option<Vec<Part>>,
    /// Defaults to your default networks (settings).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub networks: Option<Vec<Network>>,
    /// Specific account ids, instead of networks.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub accounts: Option<Vec<String>>,
    /// When to post. `None` posts now.
    #[serde(
        skip_serializing_if = "Option::is_none",
        serialize_with = "ser_opt_date"
    )]
    pub scheduled_at: Option<DateTime<Utc>>,
    /// Put the post in a posting slot instead.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub posting_time: Option<PostingSlot>,
    /// A network's own version of the post.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub overrides: Option<Overrides>,
    /// Sending the same key again returns the first post instead of posting twice. Generated for
    /// you when `None`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub idempotency_key: Option<String>,
    /// TikTok options, by account id.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tiktok: Option<HashMap<String, TikTokOptions>>,
}

impl PostCreateParams {
    /// Empty params; add to them with the setters.
    pub fn new() -> Self {
        Self::default()
    }

    /// A single-part post.
    pub fn text(mut self, text: impl Into<String>) -> Self {
        self.text = Some(text.into());
        self
    }

    /// With `text`: publish it as an X Article with this title (the text is its body in Markdown).
    pub fn article(mut self, article: Article) -> Self {
        self.article = Some(article);
        self
    }

    /// A thread: one part per post in the chain.
    pub fn parts<I, P>(mut self, parts: I) -> Self
    where
        I: IntoIterator<Item = P>,
        P: Into<Part>,
    {
        self.parts = Some(parts.into_iter().map(Into::into).collect());
        self
    }

    /// Post to these networks.
    pub fn networks(mut self, networks: impl IntoIterator<Item = Network>) -> Self {
        self.networks = Some(networks.into_iter().collect());
        self
    }

    /// Post to these account ids.
    pub fn accounts<I, S>(mut self, accounts: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        self.accounts = Some(accounts.into_iter().map(Into::into).collect());
        self
    }

    /// Schedule it.
    pub fn scheduled_at(mut self, at: impl Into<DateTime<Utc>>) -> Self {
        self.scheduled_at = Some(at.into());
        self
    }

    /// Put it in a posting slot ([`PostingSlot::Next`] for the next open one).
    pub fn posting_time(mut self, slot: impl Into<PostingSlot>) -> Self {
        self.posting_time = Some(slot.into());
        self
    }

    /// A network's own version of the post.
    pub fn overrides(mut self, overrides: Overrides) -> Self {
        self.overrides = Some(overrides);
        self
    }

    /// Your own idempotency key.
    pub fn idempotency_key(mut self, key: impl Into<String>) -> Self {
        self.idempotency_key = Some(key.into());
        self
    }
}

/// What [`Posts::update`](crate::resources::Posts::update) takes. Only the fields you set change.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PostUpdateParams {
    /// New text for a single-part post. An Article keeps its title and cover; to change those,
    /// send `parts` with `article`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    /// New parts.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub parts: Option<Vec<Part>>,
    /// A new time.
    #[serde(
        skip_serializing_if = "Option::is_none",
        serialize_with = "ser_opt_date"
    )]
    pub scheduled_at: Option<DateTime<Utc>>,
    /// Move it to a posting slot ([`PostingSlot::Next`]: the next one open on all its accounts).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub posting_time: Option<PostingSlot>,
    /// A network's own version of the post.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub overrides: Option<Overrides>,
    /// TikTok options, by account id.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tiktok: Option<HashMap<String, TikTokOptions>>,
}

impl PostUpdateParams {
    /// Empty params; add to them with the setters.
    pub fn new() -> Self {
        Self::default()
    }

    /// New text. An Article keeps its title and cover; to change those, send parts with an article.
    pub fn text(mut self, text: impl Into<String>) -> Self {
        self.text = Some(text.into());
        self
    }

    /// New parts.
    pub fn parts<I, P>(mut self, parts: I) -> Self
    where
        I: IntoIterator<Item = P>,
        P: Into<Part>,
    {
        self.parts = Some(parts.into_iter().map(Into::into).collect());
        self
    }

    /// A new time.
    pub fn scheduled_at(mut self, at: impl Into<DateTime<Utc>>) -> Self {
        self.scheduled_at = Some(at.into());
        self
    }

    /// Move it to a posting slot.
    pub fn posting_time(mut self, slot: impl Into<PostingSlot>) -> Self {
        self.posting_time = Some(slot.into());
        self
    }
}

/// What [`Posts::list`](crate::resources::Posts::list) takes.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct PostListParams {
    /// Start of a calendar range. With it, posts come earliest first; otherwise newest first.
    pub from: Option<DateTime<Utc>>,
    /// End of a calendar range.
    pub to: Option<DateTime<Utc>>,
    /// Only posts with these statuses.
    pub status: Vec<PostStatus>,
    /// Posts per page, 1–500.
    pub limit: Option<u32>,
    /// Only posts changed at or after this time, least recently changed first. Use the
    /// `updated_at` of the last post you saw.
    pub updated_since: Option<DateTime<Utc>>,
    /// `next_cursor` from the page before.
    pub cursor: Option<String>,
}

impl PostListParams {
    /// Empty params; add to them with the setters.
    pub fn new() -> Self {
        Self::default()
    }

    /// Start of a calendar range.
    pub fn from(mut self, from: impl Into<DateTime<Utc>>) -> Self {
        self.from = Some(from.into());
        self
    }

    /// End of a calendar range.
    pub fn to(mut self, to: impl Into<DateTime<Utc>>) -> Self {
        self.to = Some(to.into());
        self
    }

    /// Only posts with these statuses.
    pub fn status(mut self, status: impl IntoIterator<Item = PostStatus>) -> Self {
        self.status = status.into_iter().collect();
        self
    }

    /// Posts per page, 1–500.
    pub fn limit(mut self, limit: u32) -> Self {
        self.limit = Some(limit);
        self
    }

    /// Only posts changed (published, failed, edited…) at or after this time, least recently
    /// changed first. Use the `updated_at` of the last post you saw.
    pub fn updated_since(mut self, since: impl Into<DateTime<Utc>>) -> Self {
        self.updated_since = Some(since.into());
        self
    }

    /// The page after this cursor.
    pub fn cursor(mut self, cursor: impl Into<String>) -> Self {
        self.cursor = Some(cursor.into());
        self
    }
}

/// Why a post failed on a network.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct TargetError {
    /// Stable code to branch on.
    pub code: String,
    /// What happened.
    pub message: Option<String>,
}

/// A post's result on one account.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct Target {
    /// Its id.
    pub id: String,
    /// The account it goes to.
    pub account_id: String,
    /// The network.
    pub network: Network,
    /// The account's handle.
    pub account: Option<String>,
    /// Where it stands.
    pub status: TargetStatus,
    /// What goes out on this network.
    #[serde(default)]
    pub parts: Vec<Part>,
    /// TikTok options.
    #[serde(default)]
    pub tiktok: Option<TikTokOptions>,
    /// Link to the live post (the first post of a thread).
    pub url: Option<String>,
    /// How many parts of a thread are out.
    #[serde(default)]
    pub parts_published: u32,
    /// Why it failed.
    pub error: Option<TargetError>,
    /// Tries so far.
    #[serde(default)]
    pub attempts: u32,
    /// When it will be tried again.
    pub next_attempt_at: Option<DateTime<Utc>>,
    /// When it went out.
    pub published_at: Option<DateTime<Utc>>,
    /// Fields this version doesn't know yet.
    #[serde(flatten)]
    pub extra: Extra,
}

/// A post and its result on each network.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct Post {
    /// Its id.
    pub id: String,
    /// Where it is in its life.
    pub status: PostStatus,
    /// A post, a thread or an Article.
    pub kind: PostKind,
    /// Its parts.
    #[serde(default)]
    pub parts: Vec<Part>,
    /// When it goes (or went) out.
    pub scheduled_at: DateTime<Utc>,
    /// The posting slot it was put in. `None` when it has a time of its own.
    pub slot_at: Option<DateTime<Utc>>,
    /// Set when it was split off another post because its accounts' posting slots differ.
    pub split_from: Option<String>,
    /// When it went out.
    pub published_at: Option<DateTime<Utc>>,
    /// The last time anything about it changed: edited, moved, or a network's result (published,
    /// failed…). Pass it to [`PostListParams::updated_since`] to pick up from there.
    pub updated_at: DateTime<Utc>,
    /// How it was made.
    pub created_via: CreatedVia,
    /// The agent that made it, if one did.
    pub created_by_agent: Option<String>,
    /// Waiting for approval in the dashboard.
    #[serde(default)]
    pub needs_approval: bool,
    /// Each network's result.
    #[serde(default)]
    pub targets: Vec<Target>,
    /// Fields this version doesn't know yet.
    #[serde(flatten)]
    pub extra: Extra,
}

/// What [`Posts::create`](crate::resources::Posts::create) returns: the post, plus any posts split
/// off it. Derefs to [`Post`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct CreatedPost {
    /// The post.
    #[serde(flatten)]
    pub post: Post,
    /// With [`PostingSlot::Next`]: posts split off for accounts whose next slots differ.
    #[serde(default)]
    pub also_created: Vec<Post>,
}

impl std::ops::Deref for CreatedPost {
    type Target = Post;
    fn deref(&self) -> &Post {
        &self.post
    }
}

/// One page of posts.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct PostPage {
    /// The posts on this page.
    pub posts: Vec<Post>,
    /// Pass it as `cursor` for the next page. `None` on the last page.
    pub next_cursor: Option<String>,
}

/// A live copy of a post on a network.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct LiveCopy {
    /// The network.
    pub network: Network,
    /// The account.
    pub account_id: String,
    /// Link to it.
    pub url: Option<String>,
}

/// What [`Posts::delete`](crate::resources::Posts::delete) returns.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct DeletedPost {
    /// Always `true`.
    pub deleted: bool,
    /// Live copies that were deleted from the networks.
    #[serde(default)]
    pub deleted_from: Vec<LiveCopy>,
    /// Live copies still on the networks.
    #[serde(default)]
    pub still_live: Vec<LiveCopy>,
}

/// An uploaded image or video.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct Media {
    /// Its id, for [`Part::media`].
    pub id: String,
    /// e.g. `image/png`, `video/mp4`.
    pub mime: String,
    /// Bytes.
    pub size: u64,
    /// What it shows, for people who can't see it.
    pub alt: Option<String>,
    /// Videos only, like the fields after it.
    pub duration_seconds: Option<f64>,
    /// Width in pixels.
    pub width: Option<u32>,
    /// Height in pixels.
    pub height: Option<u32>,
    /// Frames per second.
    pub frame_rate: Option<f64>,
    /// e.g. `avc1` (H.264) or `hvc1` (HEVC).
    pub video_codec: Option<String>,
    /// e.g. `mp4a` (AAC); `None` when the video has no sound.
    pub audio_codec: Option<String>,
    /// Fields this version doesn't know yet.
    #[serde(flatten)]
    pub extra: Extra,
}

/// A started upload. Most people want [`MediaResource::upload`](crate::resources::MediaResource::upload),
/// which does the whole thing.
#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct Upload {
    /// Its id.
    pub id: String,
    /// The id the media will have once the upload is complete.
    pub media_id: String,
    /// The file size in bytes.
    pub size: u64,
    /// Send the file in parts of this many bytes (the last one smaller).
    pub part_size: u64,
    /// How many parts.
    pub parts: u64,
    /// PUT each part to `{upload_url}/parts/{n}`, then POST `{upload_url}/complete`.
    pub upload_url: String,
    /// When the link stops working.
    pub expires_at: DateTime<Utc>,
}

/// The upload link is a permission (anyone holding it can send the file), so it isn't shown.
impl std::fmt::Debug for Upload {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Upload")
            .field("id", &self.id)
            .field("media_id", &self.media_id)
            .field("size", &self.size)
            .field("part_size", &self.part_size)
            .field("parts", &self.parts)
            .field("upload_url", &"[redacted]")
            .field("expires_at", &self.expires_at)
            .finish()
    }
}

/// Who you are.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct User {
    /// Your id.
    pub id: String,
    /// Your name.
    pub name: String,
    /// Your email.
    pub email: String,
    /// Your plan id.
    pub plan: String,
    /// Your role.
    pub role: Role,
    /// Posting is paused.
    #[serde(default)]
    pub paused: bool,
}

/// The session the key opens.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Session {
    /// Opened from a link an agent was given: approving, keys and agents need an email sign-in.
    pub limited: bool,
}

/// A plan's id and name.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct PlanName {
    /// e.g. `starter`.
    pub id: String,
    /// e.g. `Plus`.
    pub name: String,
}

/// Your plan, its limits and what you've used.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct Plan {
    /// The plan.
    pub plan: PlanName,
    /// Its limits (`null` = no limit). See the API reference for the fields.
    #[serde(default)]
    pub limits: Map<String, Value>,
    /// Today, in your timezone.
    pub day: String,
    /// This month.
    pub month: String,
    /// What you've used.
    #[serde(default)]
    pub used: Map<String, Value>,
    /// Other fields (`linkCredits`, `accounts`…).
    #[serde(flatten)]
    pub extra: Extra,
}

/// Your billing state.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct Billing {
    /// Whether paid plans can be bought now.
    #[serde(default)]
    pub available: bool,
    /// Paying through Stripe.
    #[serde(default)]
    pub subscribed: bool,
    /// Subscription status, e.g. `active` or `past_due`.
    pub status: Option<String>,
    /// Next renewal, or when a cancelled plan ends.
    pub period_end: Option<DateTime<Utc>>,
    /// The plan ends at `period_end`.
    #[serde(default)]
    pub cancel_at_period_end: bool,
    /// Fields this version doesn't know yet.
    #[serde(flatten)]
    pub extra: Extra,
}

/// You, your settings, connected accounts, and your plan with what you've used.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct Me {
    /// Who you are.
    pub user: User,
    /// The session the key opens.
    pub session: Session,
    /// Your settings.
    pub settings: Settings,
    /// Your connected accounts.
    #[serde(default)]
    pub accounts: Vec<Account>,
    /// Networks you can connect and post to now.
    #[serde(default)]
    pub connectable_networks: Vec<Network>,
    /// Your plan and what you've used.
    pub plan: Plan,
    /// Your billing state.
    pub billing: Billing,
    /// Fields this version doesn't know yet.
    #[serde(flatten)]
    pub extra: Extra,
}

/// What [`MediaResource::create`](crate::resources::MediaResource::create) takes.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct MediaCreateParams {
    /// A public https link to the image or video (Dropbox and Google Drive share links work too).
    pub url: String,
    /// What it shows, for people who can't see it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub alt: Option<String>,
}

impl MediaCreateParams {
    /// Media from this link.
    pub fn new(url: impl Into<String>) -> Self {
        Self {
            url: url.into(),
            alt: None,
        }
    }

    /// What it shows, for people who can't see it.
    pub fn alt(mut self, alt: impl Into<String>) -> Self {
        self.alt = Some(alt.into());
        self
    }
}

/// What [`Uploads::create`](crate::resources::Uploads::create) takes.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct UploadCreateParams {
    /// The file size in bytes.
    pub size: u64,
    /// What it shows, for people who can't see it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub alt: Option<String>,
}

/// Options for [`MediaResource::upload`](crate::resources::MediaResource::upload).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct UploadOptions {
    /// What the image or video shows, for people who can't see it.
    pub alt: Option<String>,
    /// Defaults to the file's name.
    pub filename: Option<String>,
    /// Defaults from the file name (jpg, png, webp, gif, mp4, mov). A `video/…` type sends the
    /// file as a video whatever its name; a generic one (`application/octet-stream`) goes by the
    /// name.
    pub content_type: Option<String>,
    /// How long each request of this upload may take. Unless you set it, sending each video part
    /// and completing the upload get 10 minutes (or the client's timeout, if longer), as slow
    /// connections need them.
    pub timeout: Option<std::time::Duration>,
}

impl UploadOptions {
    /// No options.
    pub fn new() -> Self {
        Self::default()
    }

    /// What it shows, for people who can't see it.
    pub fn alt(mut self, alt: impl Into<String>) -> Self {
        self.alt = Some(alt.into());
        self
    }

    /// The file name to send.
    pub fn filename(mut self, filename: impl Into<String>) -> Self {
        self.filename = Some(filename.into());
        self
    }

    /// The content type, e.g. `video/mp4`.
    pub fn content_type(mut self, content_type: impl Into<String>) -> Self {
        self.content_type = Some(content_type.into());
        self
    }

    /// How long each request of this upload may take, parts included.
    ///
    /// # Panics
    ///
    /// If `timeout` is zero, which would make every request time out at once.
    pub fn timeout(mut self, timeout: std::time::Duration) -> Self {
        assert!(
            !timeout.is_zero(),
            "socialmcp: the timeout can't be zero: every request would time out at once"
        );
        self.timeout = Some(timeout);
        self
    }
}
