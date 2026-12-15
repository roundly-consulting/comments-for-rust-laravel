//! The input structs, the metadata bag and the error statuses.

// Integer host keys; `tests/string_keys.rs` covers the `uuid-keys` / `ulid-keys` builds.
#![cfg(not(any(feature = "uuid-keys", feature = "ulid-keys")))]

mod common;

use comments_for_rust_laravel::{Comment, CommentsError, Meta, UpdateComment, WriteComment};
use package_toolkit_for_rust_laravel::reference::{ModelRef, RefKey};
use serde_json::json;

#[test]
fn metadata_reads_and_merges_like_php() {
    let mut meta = Meta::from_value(json!({"tickets": {"role": "agent"}, "x": null}));
    assert_eq!(meta.get("tickets.role"), Some(&json!("agent")));
    assert_eq!(meta.get("tickets.missing"), None);
    assert_eq!(meta.get("x.deeper"), None);
    assert!(meta.has("x"), "a key holding null is present");
    assert!(!meta.has("y"));
    meta.merge(Meta::from_pairs([("tickets", json!({"n": 5}))]));
    assert_eq!(
        meta.get("tickets.role"),
        None,
        "array_replace replaces the top-level key"
    );
    assert_eq!(meta.get("tickets.n"), Some(&json!(5)));
    assert_eq!(
        serde_json::to_value(Meta::default()).ok(),
        Some(json!([])),
        "empty is PHP's []"
    );
    assert!(Meta::from_value(json!("scalar")).is_empty());
    assert!(Meta::from_value(json!([])).is_empty());
}

#[test]
fn a_list_index_is_read_only_in_its_canonical_spelling() {
    let meta = Meta::from_value(json!({"a": ["x", "y"]}));
    assert_eq!(meta.get("a.1"), Some(&json!("y")));
    assert_eq!(meta.get("a.0"), Some(&json!("x")));
    for path in ["a.01", "a.+1", "a. 1", "a.-0"] {
        assert_eq!(meta.get(path), None, "{path}: PHP's data_get misses it");
    }
}

#[test]
fn the_inputs_build_fluently() {
    let post = ModelRef::new("PostTestModel", RefKey::Int(1));
    let ada = ModelRef::new("ActorTestModel", RefKey::Int(2));
    let write = WriteComment::new(post.clone(), "Hi")
        .by(ada.clone())
        .visible(false)
        .meta(Meta::from_pairs([("a", 1)]))
        .meta(Meta::from_pairs([("b", 2)]));
    assert_eq!(
        (write.commentable, write.author, write.visible),
        (post, Some(ada.clone()), false)
    );
    assert_eq!(write.meta.get("a"), Some(&json!(1)));
    assert_eq!(write.meta.get("b"), Some(&json!(2)));
}

#[laravel::test(app = common::create)]
async fn a_reply_and_an_edit_carry_their_comment(app: laravel::testing::prelude::Application) -> laravel::Result<()> {
    let _ = &app;
    let comment: Comment = Comment::factory().create().await?;
    let ada = ModelRef::new("ActorTestModel", RefKey::Int(2));
    let reply = WriteComment::new(comment.commentable(), "y").reply(comment.clone());
    assert_eq!(reply.parent.map(|parent| parent.id), Some(comment.id));
    let update = UpdateComment::new(comment, "Edit").by(ada.clone());
    assert_eq!((update.body.as_str(), update.editor), ("Edit", Some(ada)));
    Ok(())
}

#[test]
fn errors_map_to_php_statuses() {
    let key = ModelRef::new("x", RefKey::String("abc".to_owned()));
    for (error, status) in [
        (CommentsError::EmptyBody, 422),
        (CommentsError::BodyTooLong { max: 1 }, 422),
        (CommentsError::MaxDepthExceeded { max: 1 }, 422),
        (CommentsError::Rejected, 422),
        (CommentsError::Locked, 423),
        (CommentsError::ForeignParent, 422),
        (CommentsError::Unauthorized, 403),
        (CommentsError::InvalidMetaPath { path: "A".to_owned() }, 422),
        (CommentsError::TransferSameSubject, 422),
        (CommentsError::UnsupportedKey(key), 422),
    ] {
        assert_eq!(
            laravel::Error::from(error.clone()).status().as_u16(),
            status,
            "{error:?}"
        );
    }
    let lifted = CommentsError::lift(laravel::Error::from(CommentsError::Locked));
    assert!(matches!(lifted, CommentsError::Locked));
    assert!(matches!(
        CommentsError::lift(laravel::Error::msg("boom")),
        CommentsError::Framework(_)
    ));
    let media =
        CommentsError::from(media_library_for_rust_laravel::MediaError::MediaIsNotAnImage { uuid: "u".to_owned() });
    assert_eq!(laravel::Error::from(media.clone()).status().as_u16(), 422);
    assert!(media.media().is_some());
    assert!(CommentsError::Locked.media().is_none());
}
