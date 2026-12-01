//! Runs against a real SocialMCP API when `SOCIALMCP_TEST_API_KEY` is set (and
//! `SOCIALMCP_TEST_BASE_URL`, e.g. `http://localhost:8787/api/v1`). Without them every test here
//! returns at once. Posts are scheduled 30 days out and removed: nothing goes live.

use chrono::{Duration, DurationRound, Utc};
use futures::TryStreamExt;
use socialmcp::{
    Client, CreatedVia, PostCreateParams, PostListParams, PostStatus, PostUpdateParams,
    UploadCreateParams, UploadOptions,
};

fn live_client() -> Option<Client> {
    let key = std::env::var("SOCIALMCP_TEST_API_KEY")
        .ok()
        .filter(|k| !k.is_empty())?;
    let mut b = Client::builder().api_key(key);
    if let Ok(url) = std::env::var("SOCIALMCP_TEST_BASE_URL") {
        b = b.base_url(url);
    }
    Some(b.build().unwrap())
}

#[tokio::test]
async fn live_schedules_finds_edits_cancels_and_deletes_a_post() {
    let Some(client) = live_client() else {
        eprintln!("skipped: SOCIALMCP_TEST_API_KEY is not set");
        return;
    };
    let me = client.me().await.unwrap();
    assert!(!me.user.id.is_empty());
    assert!(!client.networks().list().await.unwrap().is_empty());
    let accounts = client.accounts().list().await.unwrap();
    let account = accounts
        .first()
        .expect("the test user needs a connected account");

    // Clear what an earlier, interrupted run left behind.
    let leftovers: Vec<_> = client
        .posts()
        .list_all(PostListParams::new().status([PostStatus::Scheduled, PostStatus::Canceled]))
        .try_filter(|p| {
            futures::future::ready(
                p.parts
                    .first()
                    .is_some_and(|x| x.text.starts_with("SDK live test")),
            )
        })
        .try_collect()
        .await
        .unwrap();
    for p in leftovers {
        client.posts().delete(&p.id).await.unwrap();
    }

    let when = (Utc::now() + Duration::days(30))
        .duration_trunc(Duration::minutes(1))
        .unwrap();
    let created = client
        .posts()
        .create(
            PostCreateParams::new()
                .text("SDK live test (never published)")
                .accounts([account.id.clone()])
                .scheduled_at(when),
        )
        .await
        .unwrap();
    assert_eq!(created.status, PostStatus::Scheduled);
    assert_eq!(created.created_via, CreatedVia::Api);
    assert_eq!(created.scheduled_at, when);

    // The same idempotency key returns the same post (an hour later: posts on one account need
    // space between them).
    let later = when + Duration::hours(1);
    let params = PostCreateParams::new()
        .text("SDK live test 2")
        .accounts([account.id.clone()])
        .scheduled_at(later)
        .idempotency_key(format!("live-{}", created.id));
    let again = client.posts().create(params.clone()).await.unwrap();
    let repeat = client.posts().create(params).await;

    let result = async {
        let repeat = repeat?;
        assert_eq!(repeat.id, again.id);

        // Just before the change (a little slack for the server's clock).
        let before_edit = Utc::now() - Duration::seconds(2);
        let edited = client
            .posts()
            .update(
                &created.id,
                PostUpdateParams::new().text("SDK live test, edited"),
            )
            .await?;
        assert_eq!(edited.parts[0].text, "SDK live test, edited");
        assert!(edited.updated_at >= before_edit, "{}", edited.updated_at);

        // The change shows up in a list of what changed since just before it.
        let changed: Vec<socialmcp::Post> = client
            .posts()
            .list_all(PostListParams::new().updated_since(before_edit))
            .try_collect()
            .await?;
        assert!(
            changed.iter().any(|p| p.id == created.id),
            "{:?}",
            changed.iter().map(|p| &p.id).collect::<Vec<_>>()
        );
        assert!(changed.iter().all(|p| p.updated_at >= before_edit));
        assert!(changed
            .windows(2)
            .all(|w| w[0].updated_at <= w[1].updated_at));

        let found: Vec<String> = client
            .posts()
            .list_all(
                PostListParams::new()
                    .from(when - Duration::days(1))
                    .to(when + Duration::days(1)),
            )
            .map_ok(|p| p.id)
            .try_collect()
            .await?;
        assert!(found.contains(&created.id), "{found:?}");

        assert_eq!(
            client.posts().cancel(&created.id).await?.status,
            PostStatus::Canceled
        );
        Ok::<_, socialmcp::Error>(())
    }
    .await;
    for id in [&created.id, &again.id] {
        client.posts().delete(id).await.unwrap();
    }
    result.unwrap();

    let err = client.posts().get(&created.id).await.unwrap_err();
    assert!(err.is_not_found(), "{err:?}");
}

#[tokio::test]
async fn live_uploads_an_image_directly_and_starts_an_upload_link() {
    let Some(client) = live_client() else {
        eprintln!("skipped: SOCIALMCP_TEST_API_KEY is not set");
        return;
    };
    // A 1×1 PNG.
    const PNG: &[u8] = &[
        0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0x00, 0x00, 0x00, 0x0d, 0x49, 0x48, 0x44,
        0x52, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00, 0x00, 0x1f,
        0x15, 0xc4, 0x89, 0x00, 0x00, 0x00, 0x0d, 0x49, 0x44, 0x41, 0x54, 0x78, 0xda, 0x63, 0xfc,
        0xcf, 0xc0, 0x50, 0x0f, 0x00, 0x04, 0x85, 0x01, 0x80, 0x84, 0xa9, 0x8c, 0x21, 0x00, 0x00,
        0x00, 0x00, 0x49, 0x45, 0x4e, 0x44, 0xae, 0x42, 0x60, 0x82,
    ];
    let direct = client
        .media()
        .upload_bytes(PNG, UploadOptions::new().filename("dot.png").alt("A dot"))
        .await
        .unwrap();
    assert_eq!(direct.mime, "image/png");
    assert_eq!(direct.alt.as_deref(), Some("A dot"));

    let up = client
        .uploads()
        .create(UploadCreateParams {
            size: PNG.len() as u64,
            alt: None,
        })
        .await
        .unwrap();
    assert_eq!(up.parts, 1);
}
