//! The recording fake.

// Integer host keys; `tests/string_keys.rs` covers the `uuid-keys` / `ulid-keys` builds.
#![cfg(not(any(feature = "uuid-keys", feature = "ulid-keys")))]

mod common;

use std::sync::Arc;

use comments_for_rust_laravel::{CommentsApi, CommentsFake, Recorded, RecordedCall, comments, on};
use laravel::testing::prelude::*;

use common::r;

#[laravel::test(app = common::create)]
async fn the_fake_records_every_call(app: Application) -> laravel::Result<()> {
    let fake = Arc::new(CommentsFake::new());
    app.swap_as(fake.clone() as Arc<dyn CommentsApi>);
    for kind in [Recorded::Posted, Recorded::Locked] {
        fake.assert_nothing_recorded(kind);
    }
    fake.assert_nothing_transferred();
    let (post, other) = (common::post().await?, common::post().await?);
    let comment = on(r(&post)).body("Nice!").post().await?;
    fake.assert_recorded(Recorded::Posted);
    fake.assert_comment(Recorded::Posted, &comment);
    fake.assert_comment_matching(Recorded::Posted, |comment| comment.comment == "Nice!");
    let api = comments().await?;
    let comment = api.update(&comment, "Nicer", None).await?;
    let comment = api.hide(&comment).await?;
    let comment = api.approve(&comment).await?;
    let comment = api.lock_thread(&comment).await?;
    let comment = api.unlock_thread(&comment).await?;
    assert!(!api.is_thread_locked(&comment).await?);
    let comment = api.delete(&comment).await?;
    let comment = api.restore(&comment).await?;
    assert!(api.history(&comment).await?.is_empty());
    assert!(!api.blocklisted("x").await?);
    api.lock(&r(&post)).await?;
    assert!(api.is_locked(&r(&post)).await?);
    api.unlock(&r(&post)).await?;
    for kind in [
        Recorded::Updated,
        Recorded::Hidden,
        Recorded::Approved,
        Recorded::ThreadLocked,
        Recorded::ThreadUnlocked,
        Recorded::Deleted,
        Recorded::Restored,
    ] {
        fake.assert_comment(kind, &comment);
    }
    fake.assert_subject(Recorded::Locked, &r(&post));
    fake.assert_subject(Recorded::Unlocked, &r(&post));
    assert!(matches!(fake.recorded(Recorded::Locked)[0], RecordedCall::Subject(_)));
    assert_eq!(api.transfer(&r(&post), &r(&other)).await?, 1);
    fake.assert_transferred();
    fake.assert_transferred_between(Some(&r(&post)), None);
    fake.assert_transferred_between(None, Some(&r(&other)));
    fake.assert_transferred_matching(|_, _, count| count == 1);
    assert_eq!(fake.transfers().len(), 1);
    assert!(api.transfer(&r(&post), &r(&post)).await.is_err());
    assert_eq!(fake.transfers().len(), 1, "a failure isn't recorded");
    Ok(())
}

#[test]
#[should_panic(expected = "Posted")]
fn the_fake_fails_on_a_missing_call() {
    CommentsFake::new().assert_recorded(Recorded::Posted);
}

#[test]
#[should_panic(expected = "transferred")]
fn the_fake_fails_on_a_missing_transfer() {
    CommentsFake::new().assert_transferred();
}

#[laravel::test(app = common::create)]
async fn a_fake_outside_the_container_records_what_it_started(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let fake = CommentsFake::new();
    let post = common::post().await?;
    let posted = fake.on(r(&post)).body("x").post().await?;
    fake.assert_comment(Recorded::Posted, &posted);
    let held = comments_for_rust_laravel::actions::HideComment::new()
        .execute(&posted)
        .await?;
    assert_eq!(fake.query().approve_all().await?, 1);
    fake.assert_comment_matching(Recorded::Approved, |comment| comment.id == held.id);
    assert_eq!(fake.for_subject(&r(&post)).hide_all().await?, 1);
    fake.assert_recorded(Recorded::Hidden);
    assert_eq!(fake.by_author(&r(&post)).delete_all().await?, 0);
    Ok(())
}
