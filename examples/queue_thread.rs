//! Put a thread in your next open posting slot.
//! cargo run --example queue_thread
use socialmcp::{Client, PostCreateParams, PostingSlot};

#[tokio::main]
async fn main() -> socialmcp::Result<()> {
    let client = Client::new()?;
    let post = client
        .posts()
        .create(
            PostCreateParams::new()
                .parts([
                    "Three things we learned shipping our first 100 releases 🧵",
                    "1. Small releases are easier to roll back.",
                    "2. Changelogs are marketing. Write them for people.",
                    "3. Post about every release. Nobody sees the ones you don’t.",
                ])
                .posting_time(PostingSlot::Next),
        )
        .await?;
    println!("Queued for {}", post.scheduled_at);
    Ok(())
}
