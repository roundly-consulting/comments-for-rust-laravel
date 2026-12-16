//! Subjects, authors, editors, mentioned and locked models keyed by UUID or ULID
//! (`COMMENTS_KEY_TYPE=uuid|ulid`), built with the `uuid-keys` / `ulid-keys` feature:
//! `cargo test --features sqlite,uuid-keys --test string_keys`. The PHP twin's string-keyed
//! `comments.key_type`.

#![cfg(any(feature = "uuid-keys", feature = "ulid-keys"))]

mod common;

use std::sync::Arc;

use comments_for_rust_laravel::{
    Comment, CommentsError, CommentsServiceProvider, GivesComments, HasComments, HostKey, MentionResolver, Mentioned,
    ModelRef, RefKey, comments, for_subject, host_key_type, on, scopes,
};
use laravel::db;
use laravel::model::{create, model};
use laravel::testing::prelude::*;

laravel::db::migrations!(fn string_migrations = "tests/string_migrations");

/// An author, editor and mentioned person keyed by UUID or ULID.
#[model(table = "members", morph = "member")]
pub struct Member {
    /// The key.
    pub id: HostKey,
}

impl GivesComments for Member {}

/// A subject keyed by UUID or ULID.
#[model(table = "articles", morph = "article")]
pub struct Article {
    /// The key.
    pub id: HostKey,
}

impl HasComments for Article {}

#[derive(Debug, db::FromRow)]
struct CountedArticle {
    id: HostKey,
    comments_count: i64,
}

fn new_key() -> HostKey {
    #[cfg(feature = "uuid-keys")]
    {
        laravel::str::uuid7()
    }
    #[cfg(feature = "ulid-keys")]
    {
        laravel::str::ulid().into()
    }
}

/// Resolves every handle to one member.
struct OneMember(ModelRef);

#[comments_for_rust_laravel::async_trait]
impl MentionResolver for OneMember {
    async fn resolve(&self, _handle: &str) -> laravel::Result<Mentioned> {
        Ok(Mentioned::Model(self.0.clone()))
    }
}

fn configure(key_type: &str) -> laravel::foundation::ApplicationBuilder {
    common::base(&[("COMMENTS_KEY_TYPE", key_type), ("COMMENTS_EDIT_HISTORY", "true")])
        .with_migrations(string_migrations())
        .with_providers(|providers| {
            providers.add(CommentsServiceProvider);
        })
}

fn keyed() -> Application {
    configure(host_key_type()).create()
}

async fn member() -> laravel::Result<Member> {
    create!(Member { id: new_key() }).await
}

async fn article() -> laravel::Result<Article> {
    create!(Article { id: new_key() }).await
}

#[laravel::test(app = keyed)]
async fn string_keyed_models_comment_edit_mention_and_lock(app: Application) -> laravel::Result<()> {
    let ada = member().await?;
    let mia = member().await?;
    let post = article().await?;
    let subject = ModelRef::of(&post);
    assert!(matches!(subject.id, RefKey::String(_)));
    app.swap_as(Arc::new(OneMember(ModelRef::of(&mia))) as Arc<dyn MentionResolver>);

    let comment = on(subject.clone())
        .by(ModelRef::of(&ada))
        .body("Hi @mia")
        .post()
        .await?;
    assert_eq!(comment.commentable(), subject);
    assert_eq!(comment.actor(), Some(ModelRef::of(&ada)));
    let mentions = comment.mentions().await?;
    assert_eq!(mentions.len(), 1);
    assert_eq!(mentions[0].mentionable(), Some(ModelRef::of(&mia)));

    let api = comments().await?;
    let edited = api.update(&comment, "Edited", Some(ModelRef::of(&mia))).await?;
    let history = api.history(&edited).await?;
    assert_eq!(history.len(), 1);
    assert_eq!(history[0].editor(), Some(ModelRef::of(&mia)));

    assert_eq!(post.comment_count().await?, 1);
    assert_eq!(for_subject(&subject).count().await?, 1);
    let lock = api.lock(&subject).await?;
    assert_eq!(lock.lockable(), subject);
    assert!(post.comments_locked().await?);
    api.unlock(&subject).await?;
    assert!(!post.comments_locked().await?);

    // The scopes correlate on the host's string key.
    let quiet = article().await?;
    let rows: Vec<CountedArticle> = db::table("articles")
        .select(["id"])
        .add_select([scopes::comment_count::<Article>().alias("comments_count")])
        .order_by(scopes::comment_count::<Article>().desc())
        .get()
        .await?;
    let rows: Vec<(HostKey, i64)> = rows.into_iter().map(|row| (row.id, row.comments_count)).collect();
    assert_eq!(rows, vec![(post.id, 1), (quiet.id, 0)]);
    let counts = scopes::comment_counts(&[subject.clone(), ModelRef::of(&quiet)]).await?;
    assert_eq!(counts.get(&subject), Some(&1));

    // Moving the comments to another string-keyed subject.
    assert_eq!(api.transfer(&subject, &ModelRef::of(&quiet)).await?, 1);
    assert_eq!(for_subject(&ModelRef::of(&quiet)).count().await?, 1);
    Ok(())
}

#[laravel::test(app = keyed)]
async fn keys_this_build_does_not_store_are_refused(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let post = article().await?;
    let id = post.id.to_string();
    // A UUID in upper case, a ULID in mixed case (either single case reads).
    let other_case = if host_key_type() == "uuid" {
        id.to_uppercase()
    } else {
        format!("{}{}", &id[..3], id[3..].to_uppercase())
    };
    let line = if host_key_type() == "uuid" {
        "Only UUID model keys"
    } else {
        "Only ULID model keys"
    };
    for subject in [ModelRef::new("article", 5_i64), ModelRef::new("article", other_case)] {
        let error = on(subject.clone()).body("Hi").post().await.unwrap_err();
        assert!(matches!(error, CommentsError::UnsupportedKey(_)), "{error:?}");
        assert!(error.to_string().starts_with(line), "{error}");
        assert!(matches!(
            for_subject(&subject).count().await,
            Err(CommentsError::UnsupportedKey(_))
        ));
    }
    // The factory takes the same keys.
    let made = Comment::factory().on(&ModelRef::of(&post)).create().await?;
    assert_eq!(made.commentable(), ModelRef::of(&post));
    Ok(())
}

/// ULIDs are bound and stored lower case, as PHP's `HasUlids` writes them, and read in either case.
#[cfg(feature = "ulid-keys")]
#[laravel::test(app = keyed)]
async fn ulid_keys_are_stored_lower_case_and_read_in_either_case(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let lower = "01hzy3m5q8v2n4k6r9t0w1x2y3";
    let upper = lower.to_ascii_uppercase();
    on(ModelRef::new("article", upper.clone())).body("Hi").post().await?;
    let stored: Vec<String> = db::table("comments")
        .select(["commentable_id"])
        .pluck("commentable_id")
        .await?;
    assert_eq!(stored, vec![lower.to_owned()]);
    for spelling in [lower.to_owned(), upper] {
        assert_eq!(for_subject(&ModelRef::new("article", spelling)).count().await?, 1);
    }
    Ok(())
}

#[laravel::test]
async fn a_key_type_other_than_the_build_stores_stops_the_boot() {
    let error = configure("bigint")
        .create()
        .boot()
        .await
        .err()
        .map_or_default(|error| error.to_string());
    assert!(error.contains("comments.key_type"), "{error}");
    assert!(error.contains(host_key_type()), "{error}");
}
