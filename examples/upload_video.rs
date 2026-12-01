//! cargo run --example upload_video -- ./demo.mp4 "A 30-second demo"
use socialmcp::{Client, Part, PostCreateParams, PostingSlot, UploadOptions};

#[tokio::main]
async fn main() -> socialmcp::Result<()> {
    let mut args = std::env::args().skip(1);
    let file = args.next().expect("usage: upload_video <file> [alt text]");
    let mut opts = UploadOptions::new();
    if let Some(alt) = args.next() {
        opts = opts.alt(alt);
    }

    let client = Client::new()?;
    let video = client.media().upload(&file, opts).await?; // streamed from disk in parts
    let post = client
        .posts()
        .create(
            PostCreateParams::new()
                .parts([Part::new("New feature, quick demo 👇").media([video.id])])
                .posting_time(PostingSlot::Next),
        )
        .await?;
    println!("Scheduled {} for {}", post.id, post.scheduled_at);
    Ok(())
}
