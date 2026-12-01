//! Runs the real client against a real local HTTP server (only the API is faked).

mod common;

use std::io::Write;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use chrono::{TimeZone, Utc};
use common::{account, media, post, settings, FakeApi, Reply};
use futures::TryStreamExt;
use serde_json::json;
use socialmcp::{
    AccountUpdate, Client, Error, ErrorKind, LatePolicy, MediaCreateParams, Network, Overrides,
    Part, PostCreateParams, PostKind, PostListParams, PostStatus, PostUpdateParams, PostingSlot,
    PostingTime, SetPostingTimesParams, SettingsUpdate, TargetStatus, UploadOptions, Weekday,
    XLongPosts, VERSION,
};

async fn setup() -> (FakeApi, Client) {
    let api = FakeApi::start().await;
    let client = Client::builder()
        .api_key("smcp_test")
        .base_url(api.url.clone())
        .max_retries(2)
        .build()
        .unwrap();
    (api, client)
}

// ---- client ----

#[tokio::test]
async fn sends_the_api_key_and_client_headers() {
    let (api, client) = setup().await;
    api.on("GET", "/api/v1/me", |_| {
        Reply::ok(json!({
            "user": { "id": "u1", "name": "Ada", "email": "ada@example.com", "plan": "free", "role": "user", "paused": false },
            "session": { "limited": false },
            "settings": settings("UTC"),
            "accounts": [account("acc_1")],
            "connectableNetworks": ["x", "linkedin", "mastodon"],
            "plan": { "plan": { "id": "free", "name": "Free" }, "limits": { "postsPerDay": 5 }, "day": "2026-12-01", "month": "2026-12", "used": { "today": 1 }, "linkCredits": { "balance": 0, "usedThisMonth": 0 }, "accounts": [] },
            "billing": { "available": true, "subscribed": false, "status": null, "periodEnd": null, "cancelAtPeriodEnd": false }
        }))
    });
    let me = client.me().await.unwrap();
    assert_eq!(me.user.id, "u1");
    assert_eq!(
        me.connectable_networks,
        [
            Network::X,
            Network::Linkedin,
            Network::Unknown("mastodon".into())
        ]
    );
    assert_eq!(me.plan.limits["postsPerDay"], 5);
    assert_eq!(me.plan.extra["linkCredits"]["balance"], 0);

    let seen = &api.seen()[0];
    assert_eq!(seen.header("authorization"), Some("Bearer smcp_test"));
    assert_eq!(seen.header("accept"), Some("application/json"));
    assert_eq!(
        seen.header("user-agent"),
        Some(format!("socialmcp-rust/{VERSION}").as_str())
    );
    assert_eq!(
        seen.header("x-socialmcp-client"),
        Some(format!("rust/{VERSION}").as_str())
    );
}

#[tokio::test]
async fn reads_the_environment_and_explains_a_missing_key() {
    // One test touches the environment, so no other test races it.
    let api = FakeApi::start().await;
    api.on("GET", "/api/v1/settings", |_| Reply::ok(settings("UTC")));
    std::env::set_var("SOCIALMCP_API_KEY", "smcp_env");
    std::env::set_var("SOCIALMCP_BASE_URL", format!("{}/", api.url));
    let client = Client::new().unwrap();
    assert_eq!(client.base_url(), api.url);
    client.settings().get().await.unwrap();
    assert_eq!(
        api.seen()[0].header("authorization"),
        Some("Bearer smcp_env")
    );

    std::env::remove_var("SOCIALMCP_API_KEY");
    std::env::remove_var("SOCIALMCP_BASE_URL");
    let err = Client::new().unwrap_err();
    assert_eq!(err.kind(), ErrorKind::Config);
    let msg = err.to_string();
    assert!(msg.contains("SOCIALMCP_API_KEY"), "{msg}");
    assert!(
        msg.contains("https://getsocialmcp.com/app/settings?section=developers"),
        "{msg}"
    );
    assert_eq!(
        Client::builder().build().unwrap_err().kind(),
        ErrorKind::Config
    );
    assert_eq!(
        Client::builder().api_key("k").build().unwrap().base_url(),
        "https://getsocialmcp.com/api/v1"
    );
}

#[tokio::test]
async fn never_shows_the_key_in_debug_output() {
    let (_api, client) = setup().await;
    let debug = format!("{client:?}");
    assert!(!debug.contains("smcp_test"), "{debug}");
    assert!(debug.contains("redacted"));

    let builder = Client::builder()
        .api_key("smcp_secret")
        .base_url("http://localhost:1");
    let debug = format!("{builder:?} {builder:#?}");
    assert!(!debug.contains("smcp_secret"), "{debug}");
    assert!(debug.contains("redacted"), "{debug}");
}

#[tokio::test]
async fn sends_default_headers() {
    let api = FakeApi::start().await;
    api.on("GET", "/api/v1/settings", |_| Reply::ok(settings("UTC")));
    let client = Client::builder()
        .api_key("smcp_test")
        .base_url(api.url.clone())
        .default_header("x-team".parse().unwrap(), "growth".parse().unwrap())
        .build()
        .unwrap();
    client.settings().get().await.unwrap();
    assert_eq!(api.seen()[0].header("x-team"), Some("growth"));
    assert_eq!(
        api.seen()[0].header("authorization"),
        Some("Bearer smcp_test")
    );
}

#[tokio::test]
async fn its_own_headers_win_over_default_headers() {
    let api = FakeApi::start().await;
    api.on("GET", "/api/v1/settings", |_| Reply::ok(settings("UTC")));
    let client = Client::builder()
        .api_key("smcp_test")
        .base_url(api.url.clone())
        .default_header("user-agent".parse().unwrap(), "mine".parse().unwrap())
        .default_header(
            "x-socialmcp-client".parse().unwrap(),
            "mine".parse().unwrap(),
        )
        .default_header(
            "authorization".parse().unwrap(),
            "Bearer other".parse().unwrap(),
        )
        .default_header("x-team".parse().unwrap(), "growth".parse().unwrap())
        .build()
        .unwrap();
    client.settings().get().await.unwrap();
    let seen = &api.seen()[0];
    let all = |name: &str| -> Vec<String> {
        seen.headers
            .get_all(name)
            .iter()
            .map(|v| v.to_str().unwrap().to_owned())
            .collect()
    };
    assert_eq!(all("user-agent"), [format!("socialmcp-rust/{VERSION}")]);
    assert_eq!(all("x-socialmcp-client"), [format!("rust/{VERSION}")]);
    assert_eq!(all("authorization"), ["Bearer smcp_test"]);
    assert_eq!(all("x-team"), ["growth"]);
}

// ---- resources ----

#[tokio::test]
async fn calls_every_endpoint_with_the_right_method_path_query_and_body() {
    let (api, client) = setup().await;
    api.on("GET", "/api/v1/networks", |_| {
        Reply::ok(json!({ "networks": [{ "id": "x", "name": "X", "characterLimit": 280, "threads": true, "maxImages": 4 }] }))
    });
    api.on("PATCH", "/api/v1/settings", |_| {
        Reply::ok(settings("Europe/Paris"))
    });
    api.on("GET", "/api/v1/accounts", |_| {
        Reply::ok(json!({ "accounts": [account("acc_1")] }))
    });
    api.on("PATCH", "/api/v1/accounts/acc_1", |_| {
        Reply::ok(account("acc_1"))
    });
    api.on("POST", "/api/v1/accounts/connect", |_| {
        Reply::ok(json!({ "url": "https://c", "expiresAt": "2030-01-01T00:10:00.000Z" }))
    });
    api.on("PUT", "/api/v1/posting-times", |_| {
        Reply::ok(json!({ "accounts": [], "moved": 1, "kept": 0 }))
    });
    api.on("GET", "/api/v1/posting-times/open", |_| {
        Reply::ok(json!({ "open": [{ "at": "2030-01-02T09:00:00.000Z", "accountIds": [] }] }))
    });
    api.on("GET", "/api/v1/posting-times/next", |_| {
        Reply::ok(
            json!({ "next": [{ "at": "2030-01-02T09:00:00.000Z", "accountIds": ["acc_1"] }] }),
        )
    });
    api.on("POST", "/api/v1/login-links", |_| {
        Reply::ok(json!({ "url": "https://l", "expiresAt": "2030-01-01T00:10:00.000Z" }))
    });
    api.on("GET", "/api/v1/posts/pst_1", |_| Reply::ok(post(json!({}))));
    api.on("PATCH", "/api/v1/posts/pst_1", |_| {
        Reply::ok(post(json!({})))
    });
    api.on("DELETE", "/api/v1/posts/pst_1", |_| {
        Reply::ok(json!({ "deleted": true, "deletedFrom": [], "stillLive": [] }))
    });
    api.on("POST", "/api/v1/posts/pst_1/cancel", |_| {
        Reply::ok(post(json!({ "status": "canceled" })))
    });
    api.on("POST", "/api/v1/posts/pst_1/retry", |_| {
        Reply::ok(post(json!({})))
    });
    api.on("POST", "/api/v1/media", |_| {
        Reply::json(201, media("med_1", "image/png", 4, Some("A cat")))
    });
    api.on("POST", "/api/v1/uploads", |_| {
        Reply::json(201, json!({ "id": "upl_1", "mediaId": "med_2", "size": 10, "partSize": 10, "parts": 1, "uploadUrl": "https://u/upl_1", "expiresAt": "2030-01-02T00:00:00.000Z" }))
    });

    let networks = client.networks().list().await.unwrap();
    assert_eq!(networks[0].id, Network::X);
    assert_eq!(networks[0].character_limit, 280);
    let s = client
        .settings()
        .update(SettingsUpdate {
            timezone: Some("Europe/Paris".into()),
            late_policy: Some(LatePolicy::TwoHours),
            default_networks: Some(None),
            ..Default::default()
        })
        .await
        .unwrap();
    assert_eq!(s.timezone, "Europe/Paris");
    assert_eq!(client.accounts().list().await.unwrap()[0].id, "acc_1");
    client
        .accounts()
        .update(
            "acc_1",
            AccountUpdate {
                x_long_posts: Some(XLongPosts::On),
            },
        )
        .await
        .unwrap();
    client.accounts().connect(Network::Linkedin).await.unwrap();
    let set = client
        .posting_times()
        .set(SetPostingTimesParams {
            times: vec![PostingTime::new("09:00", [Weekday::Mon])],
            ..Default::default()
        })
        .await
        .unwrap();
    assert_eq!(set.moved, 1);
    let open = client
        .posting_times()
        .open(
            Utc.with_ymd_and_hms(2030, 1, 1, 0, 0, 0).unwrap(),
            Utc.with_ymd_and_hms(2030, 1, 8, 0, 0, 0).unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(open.len(), 1);
    let next = client
        .posting_times()
        .next(&["acc_1", "acc_2"], Some(3))
        .await
        .unwrap();
    assert_eq!(next[0].account_ids, ["acc_1"]);
    assert_eq!(
        next[0].at,
        Utc.with_ymd_and_hms(2030, 1, 2, 9, 0, 0).unwrap()
    );
    client
        .login_links()
        .create(Some("/app/settings"))
        .await
        .unwrap();
    client.posts().get("pst_1").await.unwrap();
    client
        .posts()
        .update(
            "pst_1",
            PostUpdateParams::new()
                .text("new")
                .scheduled_at(Utc.with_ymd_and_hms(2030, 2, 1, 10, 0, 0).unwrap()),
        )
        .await
        .unwrap();
    client.posts().delete("pst_1").await.unwrap();
    client.posts().delete_from_networks("pst_1").await.unwrap();
    assert_eq!(
        client.posts().cancel("pst_1").await.unwrap().status,
        PostStatus::Canceled
    );
    client.posts().retry("pst_1").await.unwrap();
    let m = client
        .media()
        .create(MediaCreateParams::new("https://example.com/a.png").alt("A cat"))
        .await
        .unwrap();
    assert_eq!(m.alt.as_deref(), Some("A cat"));
    let up = client
        .uploads()
        .create(socialmcp::UploadCreateParams {
            size: 10,
            alt: None,
        })
        .await
        .unwrap();
    assert_eq!(
        (up.media_id.as_str(), up.part_size, up.parts),
        ("med_2", 10, 1)
    );

    let seen = api.seen();
    let calls: Vec<String> = seen
        .iter()
        .map(|s| {
            if s.query.is_empty() {
                format!("{} {}", s.method, s.path)
            } else {
                format!("{} {}?{}", s.method, s.path, s.query)
            }
        })
        .collect();
    assert_eq!(
        calls,
        [
            "GET /api/v1/networks",
            "PATCH /api/v1/settings",
            "GET /api/v1/accounts",
            "PATCH /api/v1/accounts/acc_1",
            "POST /api/v1/accounts/connect",
            "PUT /api/v1/posting-times",
            "GET /api/v1/posting-times/open?from=2030-01-01T00%3A00%3A00.000Z&to=2030-01-08T00%3A00%3A00.000Z",
            "GET /api/v1/posting-times/next?accounts=acc_1%2Cacc_2&units=3",
            "POST /api/v1/login-links",
            "GET /api/v1/posts/pst_1",
            "PATCH /api/v1/posts/pst_1",
            "DELETE /api/v1/posts/pst_1",
            "DELETE /api/v1/posts/pst_1?fromNetworks=true",
            "POST /api/v1/posts/pst_1/cancel",
            "POST /api/v1/posts/pst_1/retry",
            "POST /api/v1/media",
            "POST /api/v1/uploads",
        ]
    );
    let bodies: Vec<_> = seen.iter().map(|s| s.json.clone()).collect();
    assert_eq!(
        bodies[1],
        Some(json!({ "timezone": "Europe/Paris", "latePolicy": "2h", "defaultNetworks": null }))
    );
    assert_eq!(bodies[3], Some(json!({ "xLongPosts": "on" })));
    assert_eq!(bodies[4], Some(json!({ "network": "linkedin" })));
    assert_eq!(
        bodies[5],
        Some(json!({ "times": [{ "time": "09:00", "days": ["mon"] }] }))
    );
    assert_eq!(bodies[8], Some(json!({ "path": "/app/settings" })));
    assert_eq!(
        bodies[10],
        Some(json!({ "text": "new", "scheduledAt": "2030-02-01T10:00:00.000Z" }))
    );
    assert_eq!(
        bodies[15],
        Some(json!({ "url": "https://example.com/a.png", "alt": "A cat" }))
    );
    assert_eq!(bodies[16], Some(json!({ "size": 10 })));
    // Bodyless calls send no JSON.
    assert_eq!(seen[0].header("content-type"), None);
}

#[tokio::test]
async fn creates_a_post_with_a_generated_idempotency_key_and_iso_dates() {
    let (api, client) = setup().await;
    api.on("POST", "/api/v1/posts", |_| {
        Reply::json(201, post(json!({})))
    });
    client
        .posts()
        .create(
            PostCreateParams::new()
                .text("Shipped")
                .networks([Network::X])
                .scheduled_at(Utc.with_ymd_and_hms(2030, 1, 1, 9, 0, 0).unwrap()),
        )
        .await
        .unwrap();
    let body = api.seen()[0].json.clone().unwrap();
    assert_eq!(body["text"], "Shipped");
    assert_eq!(body["networks"], json!(["x"]));
    assert_eq!(body["scheduledAt"], "2030-01-01T09:00:00.000Z");
    let key = body["idempotencyKey"].as_str().unwrap();
    assert!(uuid_v4(key), "{key}");
    assert_eq!(body.as_object().unwrap().len(), 4, "{body}");
}

fn uuid_v4(s: &str) -> bool {
    s.len() == 36 && s.chars().all(|c| c.is_ascii_hexdigit() || c == '-') && &s[14..15] == "4"
}

#[tokio::test]
async fn keeps_a_given_key_and_sends_threads_overrides_and_posting_slots_in_camel_case() {
    let (api, client) = setup().await;
    api.on("POST", "/api/v1/posts", |_| {
        Reply::json(
            201,
            post(json!({ "alsoCreated": [post(json!({ "id": "pst_2", "splitFrom": "pst_1" }))] })),
        )
    });
    let created = client
        .posts()
        .create(
            PostCreateParams::new()
                .parts([Part::new("One").media(["med_1"]), Part::new("Two")])
                .accounts(["acc_1"])
                .posting_time(PostingSlot::Next)
                .overrides(Overrides {
                    linkedin: Some(vec![Part::new("For LinkedIn")]),
                    ..Default::default()
                })
                .idempotency_key("mine"),
        )
        .await
        .unwrap();
    assert_eq!(created.id, "pst_1"); // derefs to Post
    assert_eq!(created.also_created[0].split_from.as_deref(), Some("pst_1"));
    assert_eq!(
        api.seen()[0].json,
        Some(json!({
            "parts": [{ "text": "One", "mediaIds": ["med_1"] }, { "text": "Two" }],
            "accounts": ["acc_1"],
            "postingTime": "next",
            "overrides": { "linkedin": [{ "text": "For LinkedIn" }] },
            "idempotencyKey": "mine"
        }))
    );

    let at = Utc.with_ymd_and_hms(2030, 3, 1, 9, 0, 0).unwrap();
    client
        .posts()
        .create(PostCreateParams::new().text("Hi").posting_time(at))
        .await
        .unwrap();
    assert_eq!(
        api.seen()[1].json.as_ref().unwrap()["postingTime"],
        "2030-03-01T09:00:00.000Z"
    );
}

#[tokio::test]
async fn reads_camel_case_responses_and_keeps_unknown_fields() {
    let (api, client) = setup().await;
    api.on("GET", "/api/v1/posts/pst_1", |_| {
        Reply::ok(post(json!({
            "kind": "thread",
            "status": "some_new_status",
            "slotAt": "2030-01-01T09:00:00.000Z",
            "createdVia": "cli",
            "brandNewField": { "a": 1 },
            "targets": [{
                "id": "tgt_1", "accountId": "acc_1", "network": "x", "account": "shipper",
                "status": "failed", "parts": [{ "text": "hello", "mediaIds": ["med_1"] }],
                "url": null, "partsPublished": 0,
                "error": { "code": "x_rejected", "message": "Duplicate" },
                "attempts": 2, "nextAttemptAt": null, "publishedAt": null
            }]
        })))
    });
    let p = client.posts().get("pst_1").await.unwrap();
    assert_eq!(p.kind, PostKind::Thread);
    assert_eq!(p.status, PostStatus::Unknown("some_new_status".into()));
    assert_eq!(p.status.as_str(), "some_new_status");
    assert_eq!(p.status.to_string(), "some_new_status");
    assert_eq!(p.created_via, socialmcp::CreatedVia::Cli);
    assert_eq!(
        p.slot_at,
        Some(Utc.with_ymd_and_hms(2030, 1, 1, 9, 0, 0).unwrap())
    );
    assert_eq!(p.extra["brandNewField"]["a"], 1);
    let t = &p.targets[0];
    assert_eq!(
        (t.account_id.as_str(), &t.status, t.attempts),
        ("acc_1", &TargetStatus::Failed, 2)
    );
    assert_eq!(t.parts[0].media_ids, ["med_1"]);
    assert_eq!(t.error.as_ref().unwrap().code, "x_rejected");
}

#[tokio::test]
async fn sends_back_enum_values_it_does_not_know_unchanged() {
    let (api, client) = setup().await;
    api.on("GET", "/api/v1/settings", |_| {
        let mut s = settings("UTC");
        s["latePolicy"] = json!("12h");
        s["defaultNetworks"] = json!(["x", "mastodon"]);
        Reply::ok(s)
    });
    api.on("PATCH", "/api/v1/settings", |_| Reply::ok(settings("UTC")));
    let current = client.settings().get().await.unwrap();
    assert_eq!(current.late_policy, LatePolicy::Unknown("12h".into()));
    client
        .settings()
        .update(SettingsUpdate {
            late_policy: Some(current.late_policy.clone()),
            default_networks: Some(current.default_networks.clone()),
            ..Default::default()
        })
        .await
        .unwrap();
    assert_eq!(
        api.seen()[1].json,
        Some(json!({ "latePolicy": "12h", "defaultNetworks": ["x", "mastodon"] }))
    );
}

#[tokio::test]
async fn list_sends_filters_and_list_all_follows_next_cursor() {
    let (api, client) = setup().await;
    api.on("GET", "/api/v1/posts", |s| match s.query_param("cursor").as_deref() {
        None => Reply::ok(json!({ "posts": [post(json!({ "id": "a" })), post(json!({ "id": "b" }))], "nextCursor": "c2" })),
        Some("c2") => Reply::ok(json!({ "posts": [post(json!({ "id": "c" }))], "nextCursor": null })),
        Some(_) => Reply::error(400, "bad_cursor", "Bad cursor"),
    });
    let ids: Vec<String> = client
        .posts()
        .list_all(
            PostListParams::new()
                .status([PostStatus::Failed, PostStatus::Missed])
                .limit(2),
        )
        .map_ok(|p| p.id)
        .try_collect()
        .await
        .unwrap();
    assert_eq!(ids, ["a", "b", "c"]);
    let queries: Vec<String> = api.seen().iter().map(|s| s.query.clone()).collect();
    assert_eq!(
        queries,
        [
            "status=failed%2Cmissed&limit=2",
            "status=failed%2Cmissed&limit=2&cursor=c2"
        ]
    );

    let page = client
        .posts()
        .list(
            PostListParams::new()
                .from(Utc.with_ymd_and_hms(2030, 1, 1, 0, 0, 0).unwrap())
                .to(Utc.with_ymd_and_hms(2030, 2, 1, 0, 0, 0).unwrap())
                .cursor("c2"),
        )
        .await
        .unwrap();
    assert_eq!(page.next_cursor, None);
    assert_eq!(
        api.seen()[2].query,
        "from=2030-01-01T00%3A00%3A00.000Z&to=2030-02-01T00%3A00%3A00.000Z&cursor=c2"
    );
}

#[tokio::test]
async fn list_all_stops_at_the_first_error() {
    let (api, client) = setup().await;
    api.on("GET", "/api/v1/posts", |s| match s.query_param("cursor") {
        None => Reply::ok(json!({ "posts": [post(json!({ "id": "a" }))], "nextCursor": "c2" })),
        Some(_) => Reply::error(401, "invalid_api_key", "Bad key"),
    });
    let mut stream = client.posts().list_all(PostListParams::new());
    assert_eq!(stream.try_next().await.unwrap().unwrap().id, "a");
    assert!(stream.try_next().await.unwrap_err().is_authentication());
}

#[tokio::test]
async fn list_all_ends_on_an_empty_next_cursor() {
    let (api, client) = setup().await;
    api.on_times("GET", "/api/v1/posts", 1, |_| {
        Reply::ok(json!({ "posts": [post(json!({ "id": "a" }))], "nextCursor": "" }))
    });
    let ids: Vec<String> = client
        .posts()
        .list_all(PostListParams::new())
        .map_ok(|p| p.id)
        .try_collect()
        .await
        .unwrap();
    assert_eq!(ids, ["a"]);
    assert_eq!(api.seen().len(), 1);
}

// ---- errors ----

#[tokio::test]
async fn turns_error_bodies_into_typed_errors_with_code_message_and_details() {
    let (api, client) = setup().await;
    api.on("POST", "/api/v1/posts", |_| {
        Reply::json(
            422,
            json!({ "error": { "code": "too_long", "message": "Too long for X (312/280).", "details": { "network": "x", "length": 312 } } }),
        )
    });
    let err = client
        .posts()
        .create(PostCreateParams::new().text("x".repeat(312)))
        .await
        .unwrap_err();
    assert!(err.is_unprocessable_entity());
    assert_eq!(err.kind(), ErrorKind::UnprocessableEntity);
    match &err {
        Error::Api {
            status,
            code,
            message,
            details,
            headers,
        } => {
            assert_eq!(*status, 422);
            assert_eq!(code, "too_long");
            assert_eq!(message, "Too long for X (312/280).");
            assert_eq!(details.as_ref().unwrap()["length"], 312);
            assert_eq!(headers.get("content-type").unwrap(), "application/json");
        }
        other => panic!("{other:?}"),
    }
    assert_eq!(
        err.to_string(),
        "Too long for X (312/280). (HTTP 422, too_long)"
    );
    assert_eq!(api.seen().len(), 1);
}

#[tokio::test]
async fn maps_every_status_to_its_kind_and_copes_with_a_body_that_is_not_json() {
    let (api, client) = setup().await;
    let cases = [
        (400, ErrorKind::BadRequest),
        (401, ErrorKind::Authentication),
        (403, ErrorKind::PermissionDenied),
        (404, ErrorKind::NotFound),
        (409, ErrorKind::Conflict),
        (410, ErrorKind::Gone),
        (413, ErrorKind::PayloadTooLarge),
        (415, ErrorKind::UnsupportedMediaType),
        (422, ErrorKind::UnprocessableEntity),
        (429, ErrorKind::RateLimit),
        (418, ErrorKind::OtherApi),
        (501, ErrorKind::InternalServer),
    ];
    let client = client.with_max_retries(0);
    for (status, kind) in cases {
        let path = format!("/api/v1/posts/s{status}");
        api.on("GET", &path, move |_| Reply::error(status, "c", "m"));
        let err = client.posts().get(&format!("s{status}")).await.unwrap_err();
        assert_eq!(
            (err.status(), err.kind(), err.code()),
            (Some(status), kind, Some("c"))
        );
    }

    api.on("GET", "/api/v1/posts/nope", |_| Reply::Raw {
        status: 404,
        content_type: "text/plain",
        body: "Not here".into(),
    });
    let err = client.posts().get("nope").await.unwrap_err();
    assert!(err.is_not_found());
    assert_eq!(err.code(), Some("unknown"));
    assert!(matches!(&err, Error::Api { message, .. } if message == "Not here"));
}

#[tokio::test]
async fn reports_a_success_body_it_cannot_read() {
    let (api, client) = setup().await;
    api.on("GET", "/api/v1/posts/pst_1", |_| {
        Reply::ok(json!({ "id": 5 }))
    });
    let err = client.posts().get("pst_1").await.unwrap_err();
    assert_eq!(err.kind(), ErrorKind::Decode);
}

// ---- retries ----

#[tokio::test]
async fn retries_503_honouring_retry_after_and_sends_the_same_idempotency_key() {
    let (api, client) = setup().await;
    api.on_times("POST", "/api/v1/posts", 1, |_| {
        Reply::error(503, "busy", "Busy").with_header("retry-after", "0")
    });
    api.on("POST", "/api/v1/posts", |_| {
        Reply::json(201, post(json!({})))
    });
    let started = Instant::now();
    client
        .posts()
        .create(PostCreateParams::new().text("Hi"))
        .await
        .unwrap();
    assert!(
        started.elapsed() < Duration::from_millis(400),
        "{:?}",
        started.elapsed()
    );
    let seen = api.seen();
    assert_eq!(seen.len(), 2);
    let key = |i: usize| seen[i].json.as_ref().unwrap()["idempotencyKey"].clone();
    assert_eq!(key(0), key(1));
}

#[tokio::test]
async fn waits_as_long_as_retry_after_says() {
    let (api, client) = setup().await;
    api.on_times("GET", "/api/v1/settings", 1, |_| {
        Reply::error(503, "busy", "Busy").with_header("retry-after", "1")
    });
    api.on("GET", "/api/v1/settings", |_| Reply::ok(settings("UTC")));
    let started = Instant::now();
    client.settings().get().await.unwrap();
    let waited = started.elapsed();
    assert!(
        waited >= Duration::from_millis(950) && waited < Duration::from_secs(3),
        "{waited:?}"
    );
}

#[tokio::test]
async fn backs_off_without_retry_after_and_gives_up_after_max_retries() {
    let (api, client) = setup().await;
    api.on("GET", "/api/v1/me", |_| {
        Reply::error(500, "internal", "Oops")
    });
    let started = Instant::now();
    let err = client.me().await.unwrap_err();
    // 0.5 s then 1 s, each with up to 25% jitter off.
    let waited = started.elapsed();
    assert!(
        waited >= Duration::from_millis(1100) && waited < Duration::from_secs(3),
        "{waited:?}"
    );
    assert!(err.is_server_error());
    assert_eq!(err.code(), Some("internal"));
    assert_eq!(api.seen().len(), 3);
}

#[tokio::test]
async fn never_retries_429_or_422() {
    let (api, client) = setup().await;
    api.on("POST", "/api/v1/posts", |_| {
        Reply::error(429, "daily_limit", "Limit")
    });
    api.on("PATCH", "/api/v1/posts/pst_1", |_| {
        Reply::error(422, "too_long", "Too long")
    });
    let err = client
        .posts()
        .create(PostCreateParams::new().text("Hi"))
        .await
        .unwrap_err();
    assert!(err.is_rate_limit());
    let err = client
        .posts()
        .update("pst_1", PostUpdateParams::new().text("Hi"))
        .await
        .unwrap_err();
    assert!(err.is_unprocessable_entity());
    assert_eq!(api.seen().len(), 2);
}

#[tokio::test]
async fn retries_a_dropped_connection_then_reports_it() {
    let (api, client) = setup().await;
    api.on("GET", "/api/v1/me", |_| Reply::Drop);
    let err = client.with_max_retries(1).me().await.unwrap_err();
    assert!(matches!(err, Error::Connection { .. }), "{err:?}");
    assert!(err.is_connection() && !err.is_timeout());
    assert_eq!(api.seen().len(), 2);
}

#[tokio::test]
async fn recovers_when_a_retry_succeeds_after_a_dropped_connection() {
    let (api, client) = setup().await;
    api.on_times("GET", "/api/v1/settings", 1, |_| Reply::Drop);
    api.on("GET", "/api/v1/settings", |_| Reply::ok(settings("UTC")));
    assert_eq!(client.settings().get().await.unwrap().timezone, "UTC");
    assert_eq!(api.seen().len(), 2);
}

#[tokio::test]
async fn times_out() {
    let (api, client) = setup().await;
    api.on("GET", "/api/v1/me", |_| Reply::Hang);
    let err = client
        .with_timeout(Duration::from_millis(100))
        .with_max_retries(0)
        .me()
        .await
        .unwrap_err();
    assert!(err.is_timeout() && err.is_connection(), "{err:?}");
    assert!(matches!(err, Error::Timeout { after, .. } if after == Duration::from_millis(100)));
}

#[test]
fn refuses_a_zero_timeout() {
    let err = Client::builder()
        .api_key("k")
        .timeout(Duration::ZERO)
        .build()
        .unwrap_err();
    assert_eq!(err.kind(), ErrorKind::Config);
    assert!(err.to_string().contains("timeout"), "{err}");

    let client = Client::builder().api_key("k").build().unwrap();
    let panicked = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        client.with_timeout(Duration::ZERO)
    }));
    assert!(panicked.is_err());
}

#[tokio::test]
async fn reports_a_server_that_is_not_there() {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/api/v1", listener.local_addr().unwrap());
    drop(listener);
    let client = Client::builder()
        .api_key("k")
        .base_url(url)
        .max_retries(0)
        .build()
        .unwrap();
    assert_eq!(client.me().await.unwrap_err().kind(), ErrorKind::Connection);
}

// ---- media.upload ----

fn temp_file(name: &str, bytes: &[u8]) -> (tempfile::TempDir, std::path::PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join(name);
    std::fs::File::create(&path)
        .unwrap()
        .write_all(bytes)
        .unwrap();
    (dir, path)
}

#[tokio::test]
async fn sends_an_image_as_multipart_with_alt_text() {
    let (api, client) = setup().await;
    api.on("POST", "/api/v1/media", |_| {
        Reply::json(201, media("med_img", "image/png", 4, Some("Logo")))
    });
    let (_dir, path) = temp_file("logo.png", &[0x89, 0x50, 0x4e, 0x47]);
    let m = client
        .media()
        .upload(&path, UploadOptions::new().alt("Logo"))
        .await
        .unwrap();
    assert_eq!(m.id, "med_img");

    let s = &api.seen()[0];
    assert!(s
        .header("content-type")
        .unwrap()
        .starts_with("multipart/form-data; boundary="));
    assert_eq!(s.header("authorization"), Some("Bearer smcp_test"));
    let text = String::from_utf8_lossy(&s.body);
    assert!(
        text.contains("name=\"file\"; filename=\"logo.png\""),
        "{text}"
    );
    assert!(
        text.contains("Content-Type: image/png") || text.contains("content-type: image/png"),
        "{text}"
    );
    assert!(text.contains("name=\"alt\""), "{text}");
    assert!(text.contains("Logo"));
    assert!(s.body.windows(4).any(|w| w == [0x89, 0x50, 0x4e, 0x47]));
}

#[tokio::test]
async fn streams_a_video_from_disk_in_parts_to_the_upload_link_without_the_key() {
    let (api, client) = setup().await;
    let size = 25u64;
    let origin = api.origin.clone();
    api.on("POST", "/api/v1/uploads", move |_| {
        Reply::json(201, json!({ "id": "upl_1", "mediaId": "med_vid", "size": size, "partSize": 10, "parts": 3, "uploadUrl": format!("{origin}/u/upl_1"), "expiresAt": "2030-01-02T00:00:00.000Z" }))
    });
    let failed_once = Arc::new(AtomicBool::new(false));
    let f = failed_once.clone();
    api.on_prefix("PUT", "/u/upl_1/parts/", move |s| {
        if s.path.ends_with("/2") && !f.swap(true, Ordering::SeqCst) {
            return Reply::error(503, "busy", "Busy").with_header("retry-after", "0");
        }
        Reply::ok(json!({ "ok": true }))
    });
    api.on("POST", "/u/upl_1/complete", move |_| {
        Reply::ok(media("med_vid", "video/mp4", size, Some("Demo")))
    });

    let bytes: Vec<u8> = (0..size as u8).collect();
    let (_dir, path) = temp_file("demo.mp4", &bytes);
    let m = client
        .media()
        .upload(&path, UploadOptions::new().alt("Demo"))
        .await
        .unwrap();
    assert_eq!(m.id, "med_vid");

    let seen = api.seen();
    assert_eq!(seen[0].path, "/api/v1/uploads");
    assert_eq!(seen[0].json, Some(json!({ "size": 25, "alt": "Demo" })));
    let parts: Vec<_> = seen.iter().filter(|s| s.method == "PUT").collect();
    assert_eq!(
        parts.iter().map(|p| p.path.as_str()).collect::<Vec<_>>(),
        [
            "/u/upl_1/parts/1",
            "/u/upl_1/parts/2",
            "/u/upl_1/parts/2",
            "/u/upl_1/parts/3"
        ]
    );
    for p in &parts {
        assert_eq!(p.header("authorization"), None);
        assert_eq!(p.header("x-socialmcp-client"), None);
        assert_eq!(p.header("content-type"), Some("application/octet-stream"));
        assert_eq!(
            p.header("content-length")
                .unwrap()
                .parse::<usize>()
                .unwrap(),
            p.body.len()
        );
    }
    assert_eq!(&parts[0].body[..], &bytes[0..10]);
    assert_eq!(&parts[1].body[..], &bytes[10..20]);
    assert_eq!(&parts[2].body[..], &bytes[10..20]); // the retry sends the same bytes again
    assert_eq!(&parts[3].body[..], &bytes[20..25]);
    let complete = seen.last().unwrap();
    assert_eq!(
        (complete.method.as_str(), complete.path.as_str()),
        ("POST", "/u/upl_1/complete")
    );
    assert_eq!(complete.header("authorization"), None);
}

#[tokio::test]
async fn sends_an_image_over_5_mb_through_the_upload_link() {
    let (api, client) = setup().await;
    let origin = api.origin.clone();
    api.on("POST", "/api/v1/uploads", move |s| {
        let size = s.json.as_ref().unwrap()["size"].as_u64().unwrap();
        Reply::json(201, json!({ "id": "upl_2", "mediaId": "med_big", "size": size, "partSize": 8 * 1024 * 1024, "parts": 1, "uploadUrl": format!("{origin}/u/upl_2"), "expiresAt": "2030-01-02T00:00:00.000Z" }))
    });
    api.on("PUT", "/u/upl_2/parts/1", |_| Reply::ok(json!({})));
    api.on("POST", "/u/upl_2/complete", |_| {
        Reply::ok(media("med_big", "image/png", 1, None))
    });
    let big = vec![7u8; 5 * 1024 * 1024 + 1];
    let m = client
        .media()
        .upload_bytes(big, UploadOptions::new().filename("big.png"))
        .await
        .unwrap();
    assert_eq!(m.id, "med_big");
    let seen = api.seen();
    assert_eq!(seen[0].json, Some(json!({ "size": 5 * 1024 * 1024 + 1 })));
    assert_eq!(
        seen.iter().find(|s| s.method == "PUT").unwrap().body.len(),
        5 * 1024 * 1024 + 1
    );
}

#[tokio::test]
async fn sends_video_bytes_in_parts_and_stops_when_a_part_keeps_failing() {
    let (api, client) = setup().await;
    let origin = api.origin.clone();
    api.on("POST", "/api/v1/uploads", move |_| {
        Reply::json(201, json!({ "id": "upl_3", "mediaId": "med_3", "size": 6, "partSize": 4, "parts": 2, "uploadUrl": format!("{origin}/u/upl_3/"), "expiresAt": "2030-01-02T00:00:00.000Z" }))
    });
    api.on("PUT", "/u/upl_3/parts/1", |_| Reply::ok(json!({})));
    api.on("PUT", "/u/upl_3/parts/2", |_| {
        Reply::error(410, "upload_expired", "Expired")
    });
    let err = client
        .media()
        .upload_bytes(
            vec![1u8, 2, 3, 4, 5, 6],
            UploadOptions::new().content_type("video/quicktime"),
        )
        .await
        .unwrap_err();
    assert!(err.is_gone());
    let seen = api.seen();
    assert_eq!(seen.len(), 3); // create, part 1, part 2 (a 410 isn't retried); no complete
    assert_eq!(&seen[1].body[..], &[1, 2, 3, 4]);
    assert_eq!(&seen[2].body[..], &[5, 6]);
}

#[tokio::test]
async fn refuses_an_upload_link_whose_parts_do_not_fit_the_file() {
    // (parts, partSize) the API might wrongly answer for a 25-byte file.
    for (parts, part_size) in [(4u64, 10u64), (2, 10), (1, 0)] {
        let (api, client) = setup().await;
        let origin = api.origin.clone();
        api.on("POST", "/api/v1/uploads", move |_| {
            Reply::json(201, json!({ "id": "upl_9", "mediaId": "med_9", "size": 25, "partSize": part_size, "parts": parts, "uploadUrl": format!("{origin}/u/upl_9"), "expiresAt": "2030-01-02T00:00:00.000Z" }))
        });
        api.on_prefix("PUT", "/u/upl_9/parts/", |_| Reply::ok(json!({})));
        api.on("POST", "/u/upl_9/complete", |_| {
            Reply::ok(media("med_9", "video/mp4", 25, None))
        });
        let err = client
            .media()
            .upload_bytes(vec![0u8; 25], UploadOptions::new().filename("a.mp4"))
            .await
            .unwrap_err();
        assert_eq!(
            err.kind(),
            ErrorKind::InvalidResponse,
            "{parts}×{part_size}: {err}"
        );
        assert!(err.to_string().contains("parts"), "{err}");
        assert_eq!(
            api.seen().len(),
            1,
            "{parts}×{part_size}: nothing sent after create"
        );
    }
}

#[tokio::test]
async fn reports_a_file_that_is_not_there() {
    let (api, client) = setup().await;
    let err = client
        .media()
        .upload("/no/such/file.mp4", UploadOptions::new())
        .await
        .unwrap_err();
    assert_eq!(err.kind(), ErrorKind::Io);
    assert!(api.seen().is_empty());
}
