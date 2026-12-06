//! The README's usage example, run as written.

// Integer host keys; `tests/string_keys.rs` covers the `uuid-keys` / `ulid-keys` builds.
#![cfg(not(any(feature = "uuid-keys", feature = "ulid-keys")))]

mod common;

use comments_for_rust_laravel::{GivesComments, HasComments, comments, for_subject, on};
use laravel::testing::prelude::*;
use package_toolkit_for_rust_laravel::reference::ModelRef;

#[laravel::test(app = common::create)]
async fn the_readme_example_works(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let (post, user, author) = (common::post().await?, common::actor().await?, common::actor().await?);

    let comment = on(ModelRef::of(&post))
        .by(ModelRef::of(&user))
        .body("Nice write-up!")
        .post()
        .await?;

    on(ModelRef::of(&post))
        .by(ModelRef::of(&author))
        .reply(&comment)
        .body("Thanks!")
        .post()
        .await?; // a threaded reply

    let thread = post.threaded_comments().get().await?; // the public thread: approved comments + replies
    let approved = for_subject(&ModelRef::of(&post)).pending().approve_all().await?; // moderate everything held for review
    comments().await?.lock(&ModelRef::of(&post)).await?; // no new comments on this post

    assert_eq!(thread.len(), 1);
    assert_eq!(thread[0].comment.comment, "Nice write-up!");
    assert_eq!(thread[0].replies()[0].comment.comment, "Thanks!");
    assert_eq!(approved, 0);
    assert!(post.comments_locked().await?);
    assert_eq!(user.written_comments().count().await?, 1);
    Ok(())
}
