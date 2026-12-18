//! Writing, editing, moderating, locking, mentioning, querying and transferring comments.

// Integer host keys; `tests/string_keys.rs` covers the `uuid-keys` / `ulid-keys` builds.
#![cfg(not(any(feature = "uuid-keys", feature = "ulid-keys")))]

mod common;

use std::sync::Arc;

use comments_for_rust_laravel::testing::{assert_comment_count, assert_commented, assert_not_commented};
use comments_for_rust_laravel::{
    Comment, CommentLock, CommentMention, CommentPolicy, CommentRevision, CommentStatus, CommentsConfig, CommentsError,
    GivesComments, HasComments, Mentioned, Meta, UpdateComment, WriteComment, actions, by_author, comments,
    for_subject, on, query, scopes,
};
use laravel::testing::prelude::*;
use likes_for_rust_laravel::likes_as;
use package_toolkit_for_rust_laravel::async_trait;
use package_toolkit_for_rust_laravel::reference::{ModelRef, RefKey};
use reports_for_rust_laravel::data::{Decision, NewReport};
use reports_for_rust_laravel::reports;
use serde_json::json;

use common::r;

async fn with<T>(change: impl FnOnce(&mut CommentsConfig), work: impl Future<Output = T>) -> T {
    let mut settings = CommentsConfig::current();
    change(&mut settings);
    settings.scope(work).await
}

#[laravel::test(app = common::create)]
async fn a_comment_is_written_trimmed_and_approved(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let (post, ada) = (common::post().await?, common::actor().await?);
    let comment = on(r(&post)).by(r(&ada)).body("  Hi there  ").post().await?;
    assert_eq!(comment.comment, "Hi there");
    assert!(comment.is_approved() && comment.visible);
    assert_eq!(
        comment.commentable(),
        ModelRef::new("PostTestModel", RefKey::Int(post.id))
    );
    assert_eq!(comment.actor(), Some(r(&ada)));
    assert_eq!(comment.model_ref(), ModelRef::new("comment", RefKey::Int(comment.id)));
    assert_commented(&r(&post), Some("Hi there")).await;
    assert_comment_count(&r(&post), 1).await;
    let guest = comments()
        .await?
        .write(WriteComment::new(r(&post), "As a guest").visible(false))
        .await?;
    assert_eq!(guest.actor(), None);
    assert!(!guest.visible);
    assert_eq!(
        post.comment_count().await?,
        1,
        "the public count leaves the invisible one out"
    );
    assert_eq!(post.comments().count().await?, 2);
    let written = ada.write_comment(&r(&post), "Again", true).await?;
    assert_eq!(ada.written_comments().count().await?, 2);
    assert!(written.parent().await?.is_none());
    Ok(())
}

#[laravel::test(app = common::create)]
async fn a_string_key_reads_as_its_integer_only_when_canonical(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let post = common::post().await?;
    let subject = ModelRef::new("PostTestModel", RefKey::String(post.id.to_string()));
    on(subject.clone()).body("Hi").post().await?;
    assert_eq!(for_subject(&subject).count().await?, 1);
    assert_eq!(for_subject(&r(&post)).count().await?, 1);
    // `"05"`, `"+5"` and `" 5"` never alias row 5.
    for spelling in [
        format!("0{}", post.id),
        format!("+{}", post.id),
        format!(" {}", post.id),
    ] {
        let alias = ModelRef::new("PostTestModel", RefKey::String(spelling.clone()));
        assert!(
            matches!(
                on(alias.clone()).body("Hi").post().await,
                Err(CommentsError::UnsupportedKey(_))
            ),
            "{spelling}"
        );
        assert!(
            matches!(for_subject(&alias).count().await, Err(CommentsError::UnsupportedKey(_))),
            "{spelling}"
        );
        assert!(
            matches!(
                comments().await?.lock(&alias).await,
                Err(CommentsError::UnsupportedKey(_))
            ),
            "{spelling}"
        );
    }
    let junk = ModelRef::new("PostTestModel", RefKey::String("abc".to_owned()));
    assert!(matches!(
        on(junk.clone()).body("Hi").post().await,
        Err(CommentsError::UnsupportedKey(_))
    ));
    assert!(matches!(
        for_subject(&junk).get().await,
        Err(CommentsError::UnsupportedKey(_))
    ));
    Ok(())
}

#[laravel::test(app = common::create)]
async fn replies_follow_depth_and_parent_rules(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let (one, two) = (common::post().await?, common::post().await?);
    let root = on(r(&one)).body("Root").post().await?;
    let reply = on(r(&one)).body("Reply").reply(&root).post().await?;
    let deeper = with(
        |c| c.max_depth = "2".to_owned(),
        on(r(&one)).body("Too deep").reply(&reply).post(),
    )
    .await;
    assert!(matches!(deeper, Err(CommentsError::MaxDepthExceeded { max: 2 })));
    let foreign = on(r(&two)).body("Elsewhere").reply(&root).post().await;
    assert!(matches!(foreign, Err(CommentsError::ForeignParent)));
    assert_eq!(root.replies().await?.len(), 1);
    assert_eq!(reply.parent().await?.map(|parent| parent.id), Some(root.id));
    let single = with(
        |c| c.max_depth = "1".to_owned(),
        on(r(&one)).body("x").reply(&root).post(),
    )
    .await;
    assert!(matches!(single, Err(CommentsError::MaxDepthExceeded { max: 1 })));
    Ok(())
}

#[laravel::test(app = common::create)]
async fn the_body_is_validated(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let post = common::post().await?;
    assert!(matches!(
        on(r(&post)).body("\u{0} \t").post().await,
        Err(CommentsError::EmptyBody)
    ));
    let long = with(|c| c.max_length = "3".to_owned(), on(r(&post)).body("abcd").post()).await;
    assert!(matches!(long, Err(CommentsError::BodyTooLong { max: 3 })));
    let comment = on(r(&post)).body("ok").post().await?;
    let api = comments().await?;
    assert!(matches!(
        api.update(&comment, "  ", None).await,
        Err(CommentsError::EmptyBody)
    ));
    let edit = with(|c| c.max_length = "3".to_owned(), api.update(&comment, "abcd", None)).await;
    assert!(matches!(edit, Err(CommentsError::BodyTooLong { max: 3 })));
    Ok(())
}

#[laravel::test(app = common::create)]
async fn the_blocklist_rejects_holds_or_hides(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let post = common::post().await?;
    let list = |action: &'static str| {
        move |c: &mut CommentsConfig| {
            c.blocklist = r#"["spam"]"#.to_owned();
            c.blocklist_action = action.to_owned();
        }
    };
    let rejected = with(list("reject"), on(r(&post)).body("spam!").post()).await;
    assert!(matches!(rejected, Err(CommentsError::Rejected)));
    let held = with(list("pending"), on(r(&post)).body("spam!").post()).await?;
    assert!(held.is_pending());
    let hidden = with(list("hidden"), on(r(&post)).body("spam!").post()).await?;
    assert!(hidden.is_hidden());
    let required = with(|c| c.require_approval = true, on(r(&post)).body("fine").post()).await?;
    assert!(required.is_pending());
    // An edit only tightens: an approved comment edited into the blocklist is held.
    let clean = on(r(&post)).body("fine").post().await?;
    let edited = with(list("pending"), async {
        comments().await?.update(&clean, "spam", None).await
    })
    .await?;
    assert!(edited.is_pending());
    let refused = with(list("reject"), async {
        comments().await?.update(&clean, "spam", None).await
    })
    .await;
    assert!(matches!(refused, Err(CommentsError::Rejected)));
    assert!(!comments().await?.blocklisted("spam").await?);
    Ok(())
}

#[laravel::test(app = common::create)]
async fn edits_keep_a_history_when_asked(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let (post, ada) = (common::post().await?, common::actor().await?);
    let api = comments().await?;
    let comment = on(r(&post)).body("First").post().await?;
    let edited = api.update(&comment, "Second", None).await?;
    assert_eq!(edited.comment, "Second");
    assert!(api.history(&edited).await?.is_empty(), "history is off by default");
    let edited = with(
        |c| c.edit_history = true,
        Box::pin(async {
            let api = comments().await?;
            let edited = actions::UpdateComment::new()
                .execute(UpdateComment::new(edited, "Third").by(r(&ada)))
                .await?;
            api.update(&edited, "Third", None).await
        }),
    )
    .await?;
    let history = api.history(&edited).await?;
    assert_eq!(history.len(), 1);
    assert_eq!((history[0].revision, history[0].body.as_str()), (1, "Second"));
    assert_eq!(history[0].editor(), Some(r(&ada)));
    assert!(history[0].edited_at().is_some());
    assert_eq!(edited.revisions().await?.len(), 1);
    Ok(())
}

#[laravel::test(app = common::create)]
async fn deletes_and_restores(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let post = common::post().await?;
    let api = comments().await?;
    let comment = on(r(&post)).body("Bye").post().await?;
    let trashed = api.delete(&comment).await?;
    assert!(trashed.trashed());
    assert!(!trashed.is_placeholder());
    assert_not_commented(&r(&post)).await;
    assert_eq!(for_subject(&r(&post)).with_deleted().count().await?, 1);
    let shown = with(|c| c.deleted_comments = "placeholder".to_owned(), async {
        trashed.is_placeholder()
    })
    .await;
    assert!(shown);
    let restored = api.restore(&trashed).await?;
    assert!(!restored.trashed());
    assert_comment_count(&r(&post), 1).await;
    Ok(())
}

#[laravel::test(app = common::create)]
async fn subjects_and_threads_lock(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let post = common::post().await?;
    let api = comments().await?;
    let root = on(r(&post)).body("Root").post().await?;
    let lock: CommentLock = api.lock(&r(&post)).await?;
    assert_eq!(lock.lockable(), r(&post));
    assert_eq!(api.lock(&r(&post)).await?.id, lock.id, "locking twice keeps one lock");
    assert!(post.comments_locked().await?);
    assert!(matches!(
        on(r(&post)).body("x").post().await,
        Err(CommentsError::Locked)
    ));
    assert!(matches!(api.update(&root, "x", None).await, Err(CommentsError::Locked)));
    assert!(matches!(
        api.transfer(&r(&common::post().await?), &r(&post)).await,
        Err(CommentsError::Locked)
    ));
    api.unlock(&r(&post)).await?;
    api.unlock(&r(&post)).await?;
    assert!(!api.is_locked(&r(&post)).await?);
    let locked = root.lock_replies().await?;
    assert!(locked.is_locked());
    assert!(api.is_thread_locked(&locked).await?);
    assert!(matches!(
        on(r(&post)).body("x").reply(&locked).post().await,
        Err(CommentsError::Locked)
    ));
    let unlocked = locked.unlock_replies().await?;
    assert!(!unlocked.is_locked());
    on(r(&post)).body("x").reply(&unlocked).post().await?;
    Ok(())
}

#[laravel::test(app = common::create)]
async fn concurrent_subject_locks_keep_one_row(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let post = common::post().await?;
    let subject = r(&post);
    let api = comments().await?;
    let (first, second) = tokio::join!(api.lock(&subject), api.lock(&subject));
    assert_eq!(first?.id, second?.id);
    assert_eq!(CommentLock::query().count().await?, 1);
    Ok(())
}

#[laravel::test(app = common::create_with_people)]
async fn mentions_resolve_and_notify_once(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let (post, ada, bob) = (common::post().await?, common::actor().await?, common::actor().await?);
    if let Ok(mut people) = common::PEOPLE.lock() {
        people.insert("bob".to_owned(), Mentioned::Model(r(&bob)));
        people.insert("all".to_owned(), Mentioned::Group(vec![r(&ada), r(&bob)]));
        people.insert("none".to_owned(), Mentioned::Group(vec![r(&ada)]));
    }
    let held = with(
        |c| c.require_approval = true,
        on(r(&post)).by(r(&ada)).body("@bob @all @none @ghost").post(),
    )
    .await?;
    let mentions: Vec<CommentMention> = held.mentions().await?;
    let stored: Vec<(String, Option<i64>)> = mentions.iter().map(|m| (m.handle.clone(), m.mentionable_id)).collect();
    assert_eq!(
        stored,
        vec![
            ("bob".to_owned(), Some(bob.id)),
            ("all".to_owned(), Some(bob.id)),
            ("none".to_owned(), None),
            ("ghost".to_owned(), None),
        ]
    );
    assert!(
        mentions.iter().all(|mention| mention.notified_at.is_none()),
        "held mentions wait"
    );
    let approved = comments().await?.approve(&held).await?;
    let mentions = approved.mentions().await?;
    assert!(mentions[0].notified_at.is_some() && mentions[1].notified_at.is_some());
    assert_eq!(mentions[0].mentionable(), Some(r(&bob)));
    assert_eq!(
        mentions[0].mentioned_identity(),
        Some(format!("ActorTestModel|{}", bob.id))
    );
    let comment = CommentMention::query()
        .filter(CommentMention::id.eq(mentions[0].id))
        .with(CommentMention::comment)
        .first()
        .await?
        .map(|mention| mention.comment.try_loaded().map(|comment| comment.id));
    assert_eq!(comment, Some(Some(approved.id)));
    Ok(())
}

#[laravel::test(app = common::create_with_people)]
async fn an_edit_never_re_notifies_a_removed_then_re_added_mention(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let (post, bob, cy) = (common::post().await?, common::actor().await?, common::actor().await?);
    if let Ok(mut people) = common::PEOPLE.lock() {
        people.insert("bob".to_owned(), Mentioned::Model(r(&bob)));
        people.insert("Bob".to_owned(), Mentioned::Model(r(&bob)));
        people.insert("cy".to_owned(), Mentioned::Model(r(&cy)));
    }
    let comment = on(r(&post)).body("hi @bob").post().await?;
    let events = laravel::event::fake().only::<comments_for_rust_laravel::events::CommentMentioned>();
    let api = comments().await?;
    api.update(&comment, "hi @cy", None).await?;
    api.update(&comment, "hi @cy and @bob", None).await?;
    // Under another handle too: the person was notified, not the handle.
    api.update(&comment, "hi @cy", None).await?;
    let edited = api.update(&comment, "hi @cy and @Bob", None).await?;
    events.assert_dispatched_times::<comments_for_rust_laravel::events::CommentMentioned>(1);
    events.assert_dispatched_where::<comments_for_rust_laravel::events::CommentMentioned>(|event| {
        event.mention.mentionable() == Some(r(&cy))
    });
    let mentions = edited.mentions().await?;
    assert!(mentions.iter().all(|mention| mention.notified_at.is_some()));
    let recorded: Vec<(i64, String, i64)> = laravel::db::table("comment_mentions_sent")
        .select(["comment_id", "mentionable_type", "mentionable_id"])
        .order_by(laravel::db::col("id").asc())
        .get()
        .await?;
    assert_eq!(
        recorded,
        vec![
            (comment.id, "ActorTestModel".to_owned(), bob.id),
            (comment.id, "ActorTestModel".to_owned(), cy.id),
        ]
    );
    Ok(())
}

#[laravel::test(app = common::create_with_people)]
async fn approving_a_held_edit_never_re_notifies_a_re_added_mention(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let (post, bob) = (common::post().await?, common::actor().await?);
    if let Ok(mut people) = common::PEOPLE.lock() {
        people.insert("bob".to_owned(), Mentioned::Model(r(&bob)));
    }
    let comment = on(r(&post)).body("hi @bob").post().await?;
    let events = laravel::event::fake().only::<comments_for_rust_laravel::events::CommentMentioned>();
    let api = comments().await?;
    api.update(&comment, "hi there", None).await?;
    let held = with(
        |c| {
            c.blocklist = r#"["spam"]"#.to_owned();
            c.blocklist_action = "pending".to_owned();
        },
        api.update(&comment, "spam for @bob", None),
    )
    .await?;
    assert_eq!(held.status, CommentStatus::Pending);
    api.approve(&held).await?;
    events.assert_not_dispatched::<comments_for_rust_laravel::events::CommentMentioned>();
    Ok(())
}

#[laravel::test(app = common::create)]
async fn metadata_is_filterable(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let post = common::post().await?;
    let tagged = on(r(&post))
        .body("Tagged")
        .meta(Meta::from_pairs([("role", json!("agent"))]))
        .post()
        .await?;
    on(r(&post)).body("Plain").post().await?;
    assert_eq!(tagged.meta_value("role"), Some(&json!("agent")));
    assert_eq!(tagged.meta_or("missing", json!(1)), json!(1));
    assert!(tagged.has_meta("role"));
    assert!(!tagged.meta_all().is_empty());
    let found = query().where_meta("role", "agent").get().await?;
    assert_eq!(found.iter().map(|node| node.id).collect::<Vec<_>>(), vec![tagged.id]);
    assert_eq!(query().where_meta_missing("role").count().await?, 1);
    assert!(matches!(
        query().where_meta("Role", "x").count().await,
        Err(CommentsError::InvalidMetaPath { .. })
    ));
    assert!(query().where_meta_missing("..").count().await.is_err());
    Ok(())
}

#[laravel::test(app = common::create)]
async fn queries_order_paginate_and_moderate_in_bulk(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let (post, other, ada) = (common::post().await?, common::post().await?, common::actor().await?);
    let mut written = Vec::new();
    for at in 0..3 {
        app.travel_to(format!("2026-01-01T00:00:0{at}Z").parse::<laravel::time::Timestamp>()?);
        written.push(
            with(
                |c| c.require_approval = true,
                on(r(&post)).by(r(&ada)).body(format!("#{at}")).post(),
            )
            .await?,
        );
    }
    on(r(&other)).body("elsewhere").post().await?;
    let page = for_subject(&r(&post)).newest().paginate(2, Some(1)).await?;
    assert_eq!(page.total(), 3);
    assert_eq!(
        page.items().iter().map(|node| node.id).collect::<Vec<_>>(),
        vec![written[2].id, written[1].id]
    );
    assert_eq!(by_author(&r(&ada)).count().await?, 3);
    let other_id = other.id;
    let tapped = query()
        .tap(move |builder| builder.filter(Comment::commentable_id.eq(other_id)))
        .count()
        .await?;
    assert_eq!(tapped, 1);
    assert_eq!(for_subject(&r(&post)).builder()?.count().await?, 3);
    assert_eq!(for_subject(&r(&post)).pending().approve_all().await?, 3);
    assert_eq!(for_subject(&r(&post)).approved().count().await?, 3);
    assert_eq!(for_subject(&r(&post)).hide_all().await?, 3);
    assert_eq!(for_subject(&r(&post)).hidden().count().await?, 3);
    assert_eq!(for_subject(&r(&post)).delete_all().await?, 3);
    assert_eq!(for_subject(&r(&post)).count().await?, 0);
    assert_eq!(
        for_subject(&r(&post)).with_deleted().delete_all().await?,
        0,
        "bulk acts on live rows"
    );
    Ok(())
}

#[laravel::test(app = common::create)]
async fn approved_comments_follow_the_order_setting(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let post = common::post().await?;
    let mut ids = Vec::new();
    for at in 0..2 {
        app.travel_to(format!("2026-01-01T00:00:0{at}Z").parse::<laravel::time::Timestamp>()?);
        ids.push(on(r(&post)).body("x").post().await?.id);
    }
    let newest: Vec<i64> = post
        .approved_comments()
        .get()
        .await?
        .iter()
        .map(|node| node.id)
        .collect();
    assert_eq!(newest, vec![ids[1], ids[0]]);
    let oldest = with(|c| c.order = "oldest".to_owned(), async {
        post.approved_comments().get().await
    })
    .await?;
    assert_eq!(oldest.iter().map(|node| node.id).collect::<Vec<_>>(), ids);
    Ok(())
}

#[laravel::test(app = common::create)]
async fn likes_and_reports_load_onto_the_query(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let (post, ada) = (common::post().await?, common::actor().await?);
    let first = on(r(&post)).body("one").post().await?;
    let second = on(r(&post)).body("two").post().await?;
    likes_as(&ada).like(&second).await?;
    let liked = for_subject(&r(&post))
        .order_by_likes_desc()
        .with_liked_state(Some(r(&ada)))
        .get()
        .await?;
    assert_eq!(liked[0].id, second.id);
    assert!(liked[0].liked_state.as_ref().is_some_and(|state| state.is_liked));
    assert!(liked[1].liked_state.as_ref().is_some_and(|state| !state.is_liked));
    let trending = for_subject(&r(&post)).order_by_trending().get().await?;
    assert_eq!(trending[0].id, second.id);
    assert_eq!(second.like_state(None).await?.count, 1);
    let api = reports().await?;
    for guest in ["a", "b"] {
        api.create(NewReport::about(first.model_ref()).as_guest(guest)).await?;
    }
    let reported = for_subject(&r(&post))
        .most_reported()
        .with_report_counts()
        .get()
        .await?;
    assert_eq!(reported[0].id, first.id);
    assert_eq!((reported[0].report_count, reported[1].report_count), (Some(2), Some(0)));
    assert_eq!(query().reported_more_than(1).count().await?, 1);
    assert_eq!(query().reported_more_than(2).count().await?, 0);
    assert_eq!(for_subject(&r(&post)).with_report_counts().get().await?.len(), 2);
    assert!(
        query()
            .for_subject(&r(&ada))
            .with_report_counts()
            .with_liked_state(None)
            .get()
            .await?
            .is_empty()
    );
    Ok(())
}

fn create_reports_threshold() -> Application {
    common::configure_with(&[("REPORTS_THRESHOLD", "2")]).create()
}

#[laravel::test(app = create_reports_threshold)]
async fn reports_hide_a_comment(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let post = common::post().await?;
    let api = reports().await?;
    let crowded = on(r(&post)).body("crowded").post().await?;
    for guest in ["a", "b"] {
        api.create(NewReport::about(crowded.model_ref()).as_guest(guest))
            .await?;
    }
    assert!(
        Comment::query()
            .filter(Comment::id.eq(crowded.id))
            .first()
            .await?
            .is_some_and(|c| c.is_hidden())
    );
    let upheld = on(r(&post)).body("upheld").post().await?;
    let report = api.create(NewReport::about(upheld.model_ref()).as_guest("c")).await?;
    api.resolve(&report, Decision::new()).await?;
    assert!(
        Comment::query()
            .filter(Comment::id.eq(upheld.id))
            .first()
            .await?
            .is_some_and(|c| c.is_hidden())
    );
    // A report about another kind of model, or a gone comment, is left alone.
    let kept = on(r(&post)).body("kept").post().await?;
    let gone = comments().await?.delete(&kept).await?;
    let report = api.create(NewReport::about(gone.model_ref()).as_guest("d")).await;
    if let Ok(report) = report {
        api.resolve(&report, Decision::new()).await?;
    }
    assert!(
        Comment::query()
            .filter(Comment::id.eq(gone.id))
            .first()
            .await?
            .is_some_and(|c| c.is_approved())
    );
    Ok(())
}

fn create_reports_ignored() -> Application {
    common::configure_with(&[
        ("REPORTS_THRESHOLD", "1"),
        ("COMMENTS_MODERATION_AUTO_HIDE", "false"),
        ("COMMENTS_MODERATION_ON_RESOLVED", "off"),
    ])
    .create()
}

#[laravel::test(app = create_reports_ignored)]
async fn reports_can_leave_comments_alone(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let post = common::post().await?;
    let api = reports().await?;
    let comment = on(r(&post)).body("flagged").post().await?;
    let report = api.create(NewReport::about(comment.model_ref()).as_guest("a")).await?;
    assert!(
        Comment::query()
            .filter(Comment::id.eq(comment.id))
            .first()
            .await?
            .is_some_and(|c| c.is_approved()),
        "threshold"
    );
    api.resolve(&report, Decision::new()).await?;
    assert!(
        Comment::query()
            .filter(Comment::id.eq(comment.id))
            .first()
            .await?
            .is_some_and(|c| c.is_approved()),
        "resolved"
    );
    Ok(())
}

#[laravel::test(app = common::create)]
async fn transfers_move_every_comment(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let (from, to) = (common::post().await?, common::post().await?);
    let api = comments().await?;
    let kept = on(r(&from)).body("kept").post().await?;
    api.delete(&on(r(&from)).body("gone").post().await?).await?;
    assert!(matches!(
        api.transfer(&r(&from), &r(&from)).await,
        Err(CommentsError::TransferSameSubject)
    ));
    assert_eq!(api.transfer(&r(&from), &r(&to)).await?, 2);
    assert_eq!(for_subject(&r(&to)).with_deleted().count().await?, 2);
    let moved = Comment::query().filter(Comment::id.eq(kept.id)).first().await?;
    assert_eq!(
        moved.map(|comment| comment.updated_at),
        Some(kept.updated_at),
        "a transfer keeps updated_at"
    );
    Ok(())
}

#[laravel::test(app = common::create)]
async fn counts_come_in_one_query(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let (one, two, three) = (common::post().await?, common::post().await?, common::post().await?);
    on(r(&one)).body("a").post().await?;
    on(r(&one)).body("b").post().await?;
    on(r(&two)).body("c").visible(false).post().await?;
    let counts = scopes::comment_counts(&[r(&one), r(&two), r(&three)]).await?;
    assert_eq!((counts[&r(&one)], counts[&r(&two)], counts[&r(&three)]), (2, 0, 0));
    assert!(scopes::comment_counts(&[]).await?.is_empty());
    let ordered: Vec<common::Post> = common::Post::query()
        .order_by(scopes::comment_count::<common::Post>().desc())
        .get()
        .await?;
    assert_eq!(ordered[0].id, one.id);
    Ok(())
}

#[laravel::test(app = common::create)]
async fn factories_build_every_model(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let (post, ada) = (common::post().await?, common::actor().await?);
    let root = Comment::factory().on(&r(&post)).by(&r(&ada)).create().await?;
    assert!(root.is_approved() && root.visible);
    let reply = Comment::factory().reply(&root).pending().create().await?;
    assert_eq!((reply.parent_id, reply.commentable_id), (Some(root.id), post.id));
    assert!(reply.is_pending());
    assert!(Comment::factory().hidden().create().await?.is_hidden());
    assert!(Comment::factory().locked().create().await?.is_locked());
    let meta = Comment::factory().meta(Meta::from_pairs([("a", 1)])).create().await?;
    assert_eq!(meta.meta_value("a"), Some(&json!(1)));
    let revision = CommentRevision::factory()
        .on(&root)
        .number(3)
        .by(&r(&ada))
        .create()
        .await?;
    assert_eq!((revision.comment_id, revision.revision), (root.id, 3));
    let mention = CommentMention::factory().on(&root).create().await?;
    assert_eq!(mention.comment_id, root.id);
    let handle = CommentMention::factory().create().await?.handle;
    assert_ne!(handle, "");
    let lock = CommentLock::factory().on(&r(&post)).create().await?;
    assert_eq!(lock.lockable(), r(&post));
    let _ = CommentStatus::default();
    Ok(())
}

struct Strict;

#[async_trait]
impl CommentPolicy for Strict {
    async fn create(&self, user: Option<&ModelRef>, _commentable: &ModelRef) -> laravel::Result<bool> {
        Ok(user.is_some())
    }

    async fn moderate(&self, _user: Option<&ModelRef>, _comment: &Comment) -> laravel::Result<bool> {
        Ok(false)
    }
}

fn create_authorized() -> Application {
    common::configure_with(&[("COMMENTS_AUTHORIZATION", "true")])
        .with_services(|app| {
            app.instance_as(Arc::new(Strict) as Arc<dyn CommentPolicy>);
        })
        .create()
}

#[laravel::test(app = create_authorized)]
async fn the_policy_gates_every_ability(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let (post, ada) = (common::post().await?, common::actor().await?);
    assert!(matches!(
        on(r(&post)).body("x").post().await,
        Err(CommentsError::Unauthorized)
    ));
    comments_for_rust_laravel::set_actor(r(&ada)).await;
    let comment = on(r(&post)).body("x").post().await?;
    assert!(matches!(
        comments().await?.hide(&comment).await,
        Err(CommentsError::Unauthorized)
    ));
    let api = comments().await?;
    let edited = api.update(&comment, "y", None).await?;
    api.lock(&r(&post)).await?;
    api.unlock(&r(&post)).await?;
    let locked = api.lock_thread(&edited).await?;
    let unlocked = api.unlock_thread(&locked).await?;
    let deleted = api.delete(&unlocked).await?;
    api.restore(&deleted).await?;
    comments_for_rust_laravel::clear_actor().await;
    Ok(())
}

/// More comments than SQLite (32,766) binds in one statement.
const MANY: i64 = 33_000;

#[laravel::test(app = common::create)]
async fn loads_onto_more_comments_than_one_statement_binds(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let (post, ada) = (common::post().await?, common::actor().await?);
    let post_id = post.id;
    laravel::db::query!(
        "INSERT INTO comments (visible, status, commentable_type, commentable_id, comment) \
         WITH RECURSIVE d(i) AS (SELECT 0 UNION ALL SELECT i + 1 FROM d WHERE i < 999) \
         SELECT TRUE, 'approved', 'PostTestModel', {post_id}, 'bulk' FROM d AS a CROSS JOIN d AS b \
         WHERE a.i * 1000 + b.i < {MANY}"
    )
    .insert()
    .await?;
    let first = Comment::query()
        .order_by(Comment::id.asc())
        .first()
        .await?
        .expect("a comment");
    on(r(&post)).body("reply").reply(&first).post().await?;

    let nodes = for_subject(&r(&post))
        .roots_only()
        .with_replies()
        .with_liked_state(Some(r(&ada)))
        .with_report_counts()
        .get()
        .await?;

    assert_eq!(i64::try_from(nodes.len())?, MANY);
    let head = nodes
        .iter()
        .find(|node| node.id == first.id)
        .expect("the first comment");
    assert_eq!(head.replies.as_ref().map(Vec::len), Some(1));
    assert!(
        nodes
            .iter()
            .all(|node| node.report_count == Some(0) && node.liked_state.is_some())
    );
    Ok(())
}

#[laravel::test(app = common::create)]
async fn an_unsupported_key_is_translated(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let unsupported = on(ModelRef::new("x", RefKey::String("abc".to_owned())))
        .body("Hi")
        .post()
        .await
        .unwrap_err();
    assert!(matches!(unsupported, CommentsError::UnsupportedKey(_)));
    package_toolkit_for_rust_laravel::locale::set("sk");
    let slovak = unsupported.to_string();
    package_toolkit_for_rust_laravel::locale::set("en");
    assert_eq!(slovak, "Podporované sú iba celočíselné kľúče modelov, zadané: [x#abc].");
    assert_eq!(
        unsupported.to_string(),
        "Only integer model keys are supported, [x#abc] given."
    );
    Ok(())
}

#[tokio::test]
async fn outside_an_application_the_api_is_an_error_not_a_panic() {
    use comments_for_rust_laravel::{CommentsApi, CommentsManager};

    let subject = ModelRef::new("PostTestModel", 1_i64);
    let errors = [
        comments().await.err().map(|error| error.to_string()),
        CommentsManager
            .is_locked(&subject)
            .await
            .err()
            .map(|error| error.to_string()),
        CommentsManager
            .write(WriteComment::new(subject.clone(), "Hi"))
            .await
            .err()
            .map(|error| error.to_string()),
        for_subject(&subject).count().await.err().map(|error| error.to_string()),
        on(subject).body("Hi").post().await.err().map(|error| error.to_string()),
    ];
    for error in errors {
        let error = error.unwrap_or_else(|| panic!("ran outside an application"));
        assert!(error.contains("needs a running Laravel Rust application"), "{error}");
    }
}

#[laravel::test(app = common::create)]
async fn a_bulk_action_walks_every_row_whatever_the_tapped_order(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let post = common::post().await?;
    let post_id = post.id;
    laravel::db::query!(
        "INSERT INTO comments (visible, status, commentable_type, commentable_id, comment) \
         WITH RECURSIVE d(i) AS (SELECT 0 UNION ALL SELECT i + 1 FROM d WHERE i < 999) \
         SELECT TRUE, 'pending', 'PostTestModel', {post_id}, 'bulk' FROM d AS a CROSS JOIN d AS b \
         WHERE a.i * 1000 + b.i < 1005"
    )
    .insert()
    .await?;
    let approved = for_subject(&r(&post))
        .pending()
        .tap(|builder| builder.order_by(Comment::id.desc()))
        .approve_all()
        .await?;
    assert_eq!(approved, 1005);
    assert_eq!(for_subject(&r(&post)).pending().count().await?, 0);
    Ok(())
}

#[laravel::test(app = common::create_with_people)]
async fn a_mention_whose_key_this_build_cannot_store_is_a_raw_handle(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let (post, ada, bob) = (common::post().await?, common::actor().await?, common::actor().await?);
    if let Ok(mut people) = common::PEOPLE.lock() {
        people.insert(
            "team".to_owned(),
            Mentioned::Group(vec![
                ModelRef::new("bot", RefKey::String("not-an-int".to_owned())),
                r(&bob),
            ]),
        );
        people.insert(
            "bots".to_owned(),
            Mentioned::Group(vec![ModelRef::new("bot", RefKey::String("not-an-int".to_owned()))]),
        );
        people.insert(
            "bot".to_owned(),
            Mentioned::Model(ModelRef::new("bot", RefKey::String("not-an-int".to_owned()))),
        );
    }
    let comment = on(r(&post)).by(r(&ada)).body("hi @team @bots @bot").post().await?;
    let stored: Vec<(String, Option<i64>)> = comment
        .mentions()
        .await?
        .iter()
        .map(|mention| (mention.handle.clone(), mention.mentionable_id))
        .collect();
    assert_eq!(
        stored,
        vec![
            ("team".to_owned(), Some(bob.id)),
            ("bots".to_owned(), None),
            ("bot".to_owned(), None),
        ]
    );
    assert_eq!(Comment::query().count().await?, 1);
    Ok(())
}

/// A resolver that fails: the write it runs in leaves nothing behind.
struct Failing;

#[async_trait]
impl comments_for_rust_laravel::MentionResolver for Failing {
    async fn resolve(&self, _handle: &str) -> laravel::Result<Mentioned> {
        Err(laravel::Error::msg("resolver down"))
    }
}

fn create_with_failing_resolver() -> Application {
    common::configure()
        .with_services(|app| {
            app.instance_as(Arc::new(Failing) as Arc<dyn comments_for_rust_laravel::MentionResolver>);
        })
        .create()
}

#[laravel::test(app = create_with_failing_resolver)]
async fn a_failed_mention_sync_stores_no_comment(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let events = laravel::event::fake().only::<comments_for_rust_laravel::events::CommentCreated>();
    let post = common::post().await?;
    assert!(on(r(&post)).body("hi @ada").post().await.is_err());
    assert_eq!(Comment::query().count().await?, 0, "no orphaned comment");
    events.assert_not_dispatched::<comments_for_rust_laravel::events::CommentCreated>();
    on(r(&post)).body("no mentions").post().await?;
    assert_eq!(Comment::query().count().await?, 1);
    Ok(())
}

#[laravel::test(app = common::create)]
async fn a_lock_that_loses_the_race_inside_a_transaction_returns_the_winner(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let post = common::post().await?;
    let subject = r(&post);
    let api: Arc<dyn comments_for_rust_laravel::CommentsApi> = Arc::from(comments().await?);
    // Each lock in a caller's transaction: the loser's insert hits the unique index, which on
    // PostgreSQL aborts its transaction unless the insert ran in a savepoint.
    let lock = || {
        let (api, subject) = (Arc::clone(&api), subject.clone());
        laravel::db::transaction(async move |_tx| Ok(api.lock(&subject).await?))
    };
    let (first, second) = tokio::join!(lock(), lock());
    assert_eq!(first?.id, second?.id);
    assert_eq!(CommentLock::query().count().await?, 1);
    Ok(())
}
