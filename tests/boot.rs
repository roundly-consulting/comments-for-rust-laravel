//! The settings and wiring the application refuses to boot with.

// Integer host keys; `tests/string_keys.rs` covers the `uuid-keys` / `ulid-keys` builds.
#![cfg(not(any(feature = "uuid-keys", feature = "ulid-keys")))]

mod common;

use std::sync::Arc;

use comments_for_rust_laravel::{
    AttachmentVisibility, BlocklistAction, CommentOrder, CommentPolicy, CommentsConfig, CommentsServiceProvider,
    DeletedComments, OnMissing,
};
use package_toolkit_for_rust_laravel::async_trait;

#[laravel::test]
async fn the_defaults_boot() {
    common::create().boot().await.unwrap_or_else(|error| panic!("{error}"));
}

#[laravel::test]
async fn an_invalid_setting_stops_the_boot() {
    for (key, value) in [
        ("COMMENTS_KEY_TYPE", "uuid"),
        ("COMMENTS_MAX_LENGTH", "0"),
        ("COMMENTS_MAX_LENGTH", "long"),
        ("COMMENTS_MAX_DEPTH", "0"),
        ("COMMENTS_ORDER", "random"),
        ("COMMENTS_BLOCKLIST", "spam"),
        ("COMMENTS_BLOCKLIST", r#"["", "x"]"#),
        ("COMMENTS_BLOCKLIST", r#"["/(a)\\1/"]"#),
        ("COMMENTS_BLOCKLIST_ACTION", "delete"),
        ("COMMENTS_DELETED_COMMENTS", "keep"),
        ("COMMENTS_MODERATION_ON_RESOLVED", "delete"),
        ("COMMENTS_MEDIA_VISIBILITY", "secret"),
        ("COMMENTS_MEDIA_MAX_FILE_SIZE", "5MB"),
        ("COMMENTS_MEDIA_RESPONSIVE_WIDTHS", "320,wide"),
        ("COMMENTS_MEDIA_TEMPORARY_URL_LIFETIME", "-1"),
        ("COMMENTS_MEDIA_INLINE_ON_MISSING", "drop"),
    ] {
        let booted = common::configure_with(&[(key, value)]).create().boot().await;
        assert!(booted.is_err(), "{key}={value} booted");
    }
}

#[laravel::test]
async fn comments_need_registering_with_the_media_library() {
    let booted = testing_for_rust_laravel::app::configure(common::DIR, CommentsServiceProvider)
        .with_envs(common::environment(&[]))
        .create()
        .boot()
        .await;
    let error = booted.err().map_or_else(String::new, |error| error.to_string());
    assert!(error.contains("MediaLibraryServiceProvider"), "{error}");
}

struct Open;

#[async_trait]
impl CommentPolicy for Open {}

#[laravel::test]
async fn authorization_needs_a_policy() {
    let booted = common::configure_with(&[("COMMENTS_AUTHORIZATION", "true")])
        .create()
        .boot()
        .await;
    let error = booted.err().map_or_else(String::new, |error| error.to_string());
    assert!(error.contains("CommentPolicy"), "{error}");
    common::configure_with(&[("COMMENTS_AUTHORIZATION", "true")])
        .with_services(|app| {
            app.instance_as(Arc::new(Open) as Arc<dyn CommentPolicy>);
        })
        .create()
        .boot()
        .await
        .unwrap_or_else(|error| panic!("{error}"));
}

#[test]
fn the_settings_read_outside_an_application() {
    let config = CommentsConfig::current();
    assert_eq!(config.max_length().ok(), Some(5000));
    assert_eq!(config.max_depth().ok(), Some(5));
    assert_eq!(config.order().ok(), Some(CommentOrder::Latest));
    assert_eq!(config.blocklist().ok(), Some(Vec::new()));
    assert_eq!(config.blocklist_action().ok(), Some(BlocklistAction::Reject));
    assert_eq!(config.deleted_comments().ok(), Some(DeletedComments::Remove));
    assert!(!config.placeholders());
    assert_eq!(config.on_resolved().ok(), Some(true));
    assert_eq!(config.attachments_bucket(), "attachments");
    assert_eq!(
        config.attachments_visibility().ok(),
        Some(AttachmentVisibility::Private)
    );
    assert_eq!(config.disk(), None);
    assert_eq!(config.private_disk(), "local");
    assert_eq!(config.accepted_mime_types().ok(), Some(Vec::new()));
    assert_eq!(config.max_file_size().ok(), Some(None));
    assert_eq!(config.responsive_widths().ok(), Some(None));
    assert_eq!(config.temporary_url_lifetime().ok(), Some(None));
    assert_eq!(config.inline_default_variant(), "");
    assert_eq!(config.inline_on_missing().ok(), Some(OnMissing::Strip));
    assert!(config.validate().is_ok());
}
