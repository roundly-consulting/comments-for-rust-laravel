//! Attachments through the media library and inline `[media:UUID]` rendering.

// Integer host keys; `tests/string_keys.rs` covers the `uuid-keys` / `ulid-keys` builds.
#![cfg(not(any(feature = "uuid-keys", feature = "ulid-keys")))]

mod common;

use std::io::Cursor;

use comments_for_rust_laravel::{Comment, CommentNode, CommentResource, CommentsConfig, on};
use laravel::storage;
use laravel::testing::prelude::*;
use media_library_for_rust_laravel::data::AddMedia;
use media_library_for_rust_laravel::{HasMedia, Media};

use common::r;

fn png(width: u32, height: u32) -> Vec<u8> {
    let image = image::RgbImage::from_fn(width, height, |x, _| {
        image::Rgb([u8::try_from(x % 255).unwrap_or(0), 9, 9])
    });
    let mut bytes = Vec::new();
    image::DynamicImage::ImageRgb8(image)
        .write_to(&mut Cursor::new(&mut bytes), image::ImageFormat::Png)
        .expect("encodes");
    bytes
}

async fn attach(comment: &Comment, bytes: Vec<u8>, name: &str) -> laravel::Result<Media> {
    Ok(comment
        .media()
        .add(AddMedia::from_bytes(bytes, name).to_bucket(Comment::attachments_bucket()))
        .await?)
}

async fn with<T>(change: impl FnOnce(&mut CommentsConfig), work: impl Future<Output = T>) -> T {
    let mut settings = CommentsConfig::current();
    change(&mut settings);
    settings.scope(work).await
}

#[laravel::test(app = common::create)]
async fn private_attachments_render_with_signed_urls(app: Application) -> laravel::Result<()> {
    let _ = &app;
    storage::fake("local")?;
    let post = common::post().await?;
    let comment = on(r(&post)).body("draft").post().await?;
    assert!(!comment.has_attachments().await?);
    let photo = attach(&comment, png(64, 48), "photo.png").await?;
    let notes = attach(&comment, b"plain notes".to_vec(), "notes.txt").await?;
    assert!(photo.is_private() && notes.is_private());
    assert!(comment.has_attachments().await?);
    assert_eq!(comment.attachments().await?.len(), 2);
    let urls = comment.attachment_urls("missing-variant").await?;
    assert_eq!(urls.len(), 2);
    assert!(urls.iter().all(|url| url.contains("signature")), "{urls:?}");
    let body = format!(
        "<b>Look</b> [media:{}] and [media:{}|thumb] then [media:{}] gone [media:00000000-0000-4000-8000-000000000000]",
        photo.uuid, photo.uuid, notes.uuid
    );
    let comment = comments_for_rust_laravel::comments()
        .await?
        .update(&comment, &body, None)
        .await?;
    let html = comment.render_body().await?;
    assert!(html.starts_with("<b>Look</b> <img src=\""), "{html}");
    assert!(html.contains("alt=\"photo\""), "{html}");
    assert!(html.contains("<a href=\""), "{html}");
    assert!(html.contains(">notes</a>"), "{html}");
    assert!(html.ends_with(" gone "), "{html}");
    let kept = with(|c| c.media_inline_on_missing = "keep".to_owned(), comment.render_body()).await?;
    assert!(kept.ends_with("[media:00000000-0000-4000-8000-000000000000]"), "{kept}");
    let raw = with(|c| c.media_inline_enabled = false, comment.render_body()).await?;
    assert_eq!(raw, body);
    let resource = CommentResource::new()
        .with_attachments()
        .render(&CommentNode::new(comment.clone()))
        .await?;
    assert_eq!(resource["attachments"][0]["id"], photo.uuid.to_string());
    testing_for_rust_laravel::json::assert_no_class_names(&resource);
    let lifetime = with(
        |c| c.media_temporary_url_lifetime = "5".to_owned(),
        comment.attachment_url(&photo, ""),
    )
    .await?;
    assert!(lifetime.contains("signature"), "{lifetime}");
    Ok(())
}

fn create_public() -> Application {
    common::create_with(&[
        ("COMMENTS_MEDIA_VISIBILITY", "public"),
        ("COMMENTS_MEDIA_RESPONSIVE_WIDTHS", ""),
    ])
}

#[laravel::test(app = create_public)]
async fn public_attachments_render_responsively(app: Application) -> laravel::Result<()> {
    let _ = &app;
    storage::fake("public")?;
    let post = common::post().await?;
    let comment = on(r(&post)).body("draft").post().await?;
    let photo = attach(&comment, png(64, 48), "photo.png").await?;
    assert!(!photo.is_private());
    let comment = comments_for_rust_laravel::comments()
        .await?
        .update(&comment, &format!("[media:{}]", photo.uuid), None)
        .await?;
    let html = comment.render_body().await?;
    assert!(
        html.starts_with("<img src=\"") && html.contains("alt=\"photo\""),
        "{html}"
    );
    assert!(!html.contains("signature"), "{html}");
    let url = comment.resolve_attachment_url(&photo, "").await?;
    assert!(url.contains("photo.png"), "{url}");
    let plain = on(r(&post)).body("no tokens").post().await?;
    assert_eq!(plain.render_body().await?, "no tokens");
    Ok(())
}

fn create_narrow() -> Application {
    common::create_with(&[
        ("COMMENTS_MEDIA_ACCEPTED_MIME_TYPES", "image/png"),
        ("COMMENTS_MEDIA_MAX_FILE_SIZE", "100000"),
        ("COMMENTS_MEDIA_DISK", "local"),
        ("COMMENTS_MEDIA_ATTACHMENTS_BUCKET", "files"),
    ])
}

#[laravel::test(app = create_narrow)]
async fn the_bucket_follows_the_settings(app: Application) -> laravel::Result<()> {
    let _ = &app;
    storage::fake("local")?;
    let post = common::post().await?;
    let comment = on(r(&post)).body("x").post().await?;
    assert_eq!(Comment::attachments_bucket(), "files");
    attach(&comment, png(8, 8), "ok.png").await?;
    assert!(
        attach(&comment, b"text".to_vec(), "no.txt").await.is_err(),
        "the mime list narrows it"
    );
    Ok(())
}
