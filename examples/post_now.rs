//! cargo run --example post_now -- "Shipped dark mode today"
use socialmcp::{Client, PostCreateParams};

#[tokio::main]
async fn main() -> socialmcp::Result<()> {
    let text = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "Hello from the SocialMCP Rust SDK 👋".into());
    let client = Client::new()?;
    let post = client
        .posts()
        .create(PostCreateParams::new().text(text))
        .await?;
    for t in &post.targets {
        println!(
            "{} ({}): {}",
            t.network,
            t.account.as_deref().unwrap_or("?"),
            t.status
        );
    }
    Ok(())
}
