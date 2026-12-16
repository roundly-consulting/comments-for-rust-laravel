//! The PHP twin's contract fixtures: the comments tables, the text rules (blocklist, mentions,
//! inline media tokens, meta paths) and messages, and a fixed scenario's rows, events, threaded
//! JSON resource, orderings, counts and moderation flows.

// Integer host keys; `tests/string_keys.rs` covers the `uuid-keys` / `ulid-keys` builds.
#![cfg(not(any(feature = "uuid-keys", feature = "ulid-keys")))]

mod common;

use std::future::Future;

use comments_for_rust_laravel::{
    Comment, CommentNode, CommentResource, CommentsConfig, CommentsError, HasComments, Mentioned, Meta, by_author,
    comments, for_subject, meta_column, on, query, scopes,
};
use laravel::db::{self, col};
use laravel::testing::prelude::*;
use likes_for_rust_laravel::likes_as;
use package_toolkit_for_rust_laravel::locale;
use package_toolkit_for_rust_laravel::reference::{ModelRef, RefKey};
use serde_json::{Map, Value, json};

use common::{Post, r};

fn sqlite() -> laravel::Result<bool> {
    Ok(db::default_connection()?.driver() == db::Driver::Sqlite)
}

/// Compares byte for byte on SQLite (where the PHP twin wrote the fixture), by content elsewhere:
/// PostgreSQL and MySQL reorder JSON keys.
fn assert_golden(name: &str, actual: &Value) -> laravel::Result<()> {
    if sqlite()? {
        testing_for_rust_laravel::goldens::assert_bytes_match(common::DIR, name, common::php_json(actual).as_bytes());
    } else {
        testing_for_rust_laravel::goldens::assert_json_matches(common::DIR, name, actual);
    }
    Ok(())
}

/// Runs `work` with the settings `change` makes, as the PHP scenario's `config()->set` does.
async fn with<T>(change: impl FnOnce(&mut CommentsConfig), work: impl Future<Output = T>) -> T {
    let mut settings = CommentsConfig::current();
    change(&mut settings);
    settings.scope(work).await
}

fn error_of<T: std::fmt::Debug>(result: Result<T, CommentsError>) -> String {
    match result {
        Err(error) => error.to_string(),
        Ok(value) => panic!("expected the call to fail, got {value:?}"),
    }
}

#[laravel::test(app = common::create)]
async fn the_schema_matches_the_php_twin(app: Application) -> laravel::Result<()> {
    let _ = &app;
    // The golden is the PHP twin's SQLite schema; the other legs check behaviour only.
    if !sqlite()? {
        return Ok(());
    }
    testing_for_rust_laravel::schema::assert_matches_golden(
        common::DIR,
        "contract/schema.sqlite.json",
        &[
            "comments",
            "comment_mentions",
            "comment_locks",
            "comment_revisions",
            "comment_mention_notifications",
        ],
    )
    .await
}

#[laravel::test(app = common::create)]
// The scenario mirrors the PHP twin's fixture test step by step.
#[allow(clippy::too_many_lines)]
async fn the_text_rules_match_the_php_twin(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let api = comments().await?;
    let list = json!(["spam", "f*ck", "/f+ree/i", "/^start/m", "Ölfass", "a.b", "/unclosed("]).to_string();
    let bodies = [
        "This is SPAM!",
        "spammer here",
        "Free stuff",
        "ffffree",
        "go f*ck yourself",
        "Ölfass voll",
        "das ölfass",
        "aXb",
        "a.b c",
        "start\nend",
        "line\nstart",
        "line\nrestart",
        "café spam",
        "/unclosed( it",
        "nothing to see",
    ];
    let post = common::post().await?;
    let subject = r(&post);

    let mut matches = Vec::new();
    for body in bodies {
        let blocked = with(|c| c.blocklist.clone_from(&list), api.blocklisted(body)).await?;
        matches.push(json!({"body": body, "matches": blocked}));
    }

    // The held status, read through real writes: a clean write stays approved (no hold).
    let mut held = Map::new();
    for action in ["pending", "hidden", "reject"] {
        let write = |body: &'static str| {
            let subject = subject.clone();
            let list = list.clone();
            with(
                move |c| {
                    c.blocklist = list;
                    c.blocklist_action = action.to_owned();
                },
                async move { on(subject).body(body).post().await },
            )
        };
        let clean = write("all good").await?;
        assert!(clean.is_approved());
        let blocked = match write("so much spam").await {
            Ok(comment) => json!(comment.status.as_str()),
            Err(error) => json!(error.to_string()),
        };
        held.insert(action.to_owned(), json!({"clean": null, "blocked": blocked}));
    }

    let mention_bodies = [
        "hi @alice.",
        "@bob-smith, @c_d and @e.f",
        "mail me at a@b.com",
        "@@x",
        "@a.b.c... done",
        "(@paren) [@bracket]",
        "@-bad @_ok @.dot",
        "@über @x",
        "dup @a @a @A",
        "@john.doe's turn",
        "trailing @",
        "tab\t@tab",
        "@9lives @x-",
    ];
    let mut mentions = Vec::new();
    for body in mention_bodies {
        let comment = on(subject.clone()).body(body).post().await?;
        let handles: Vec<String> = comment.mentions().await?.into_iter().map(|m| m.handle).collect();
        mentions.push(json!({"body": body, "handles": handles}));
    }

    let uuid = "0a1b2c3d-4e5f-4a6b-8c7d-9e0f1a2b3c4d";
    let token_body =
        format!("See [media:{uuid}] and [media:{uuid}|thumb], not [media:123] nor [media:{uuid}|bad variant].");
    let token_comment = on(subject.clone()).body(token_body.clone()).post().await?;
    let mut rendering = Map::new();
    rendering.insert(
        "uuids".to_owned(),
        json!(comments_for_rust_laravel::media_tokens(&token_body)),
    );
    for on_missing in ["strip", "keep"] {
        let html = with(
            |c| c.media_inline_on_missing = on_missing.to_owned(),
            token_comment.render_body(),
        )
        .await?;
        rendering.insert(on_missing.to_owned(), json!(html));
    }
    let disabled = with(|c| c.media_inline_enabled = false, token_comment.render_body()).await?;
    rendering.insert("disabled".to_owned(), json!(disabled));

    let paths: Vec<Value> = [
        "tickets.role",
        "a",
        "a_1.b2",
        "Tickets.role",
        "a..b",
        ".a",
        "a.",
        "a.0",
        "0",
        "a-b",
        "a.b c",
        "",
    ]
    .into_iter()
    .map(|path| json!({"path": path, "column": meta_column(path).ok()}))
    .collect();

    let mut messages = Map::new();
    for language in ["en", "sk"] {
        locale::set(language);
        messages.insert(
            language.to_owned(),
            json!({
                "body_empty": CommentsError::EmptyBody.to_string(),
                "body_too_long": CommentsError::BodyTooLong { max: 5000 }.to_string(),
                "max_depth_exceeded": CommentsError::MaxDepthExceeded { max: 5 }.to_string(),
                "rejected": CommentsError::Rejected.to_string(),
                "locked": CommentsError::Locked.to_string(),
                "foreign_parent": CommentsError::ForeignParent.to_string(),
                "unauthorized": CommentsError::Unauthorized.to_string(),
                "invalid_meta_path": CommentsError::InvalidMetaPath { path: "Tickets.role".to_owned() }.to_string(),
                "transfer_same_subject": CommentsError::TransferSameSubject.to_string(),
            }),
        );
    }
    locale::set("en");

    assert_golden(
        "contract/text.json",
        &json!({
            "blocklist": matches,
            "held": held,
            "mentions": mentions,
            "rendering": rendering,
            "meta_paths": paths,
            "messages": messages,
        }),
    )
}

fn create_wire() -> Application {
    common::recording(common::configure_with(&[
        ("COMMENTS_EDIT_HISTORY", "true"),
        ("COMMENTS_BLOCKLIST", r#"["spam","/f+ree/i"]"#),
        ("COMMENTS_BLOCKLIST_ACTION", "pending"),
    ]))
    .with_services(|app| {
        app.instance_as(
            std::sync::Arc::new(common::People) as std::sync::Arc<dyn comments_for_rust_laravel::MentionResolver>
        );
    })
    .create()
}

fn key(id: &RefKey) -> i64 {
    match id {
        RefKey::Int(id) => *id,
        RefKey::String(id) => id.parse().unwrap_or_default(),
    }
}

/// Ids relative to the scenario's first comment, actor and post (1-based), as the PHP fixture
/// writes them.
struct Relative {
    comment: i64,
    actor: i64,
    post: i64,
}

impl Relative {
    fn comment(&self, id: Option<i64>) -> Value {
        id.map_or(Value::Null, |id| json!(id - self.comment + 1))
    }

    fn host(&self, kind: Option<&str>, id: Option<i64>) -> Value {
        match (kind, id) {
            (Some(kind), Some(id)) => {
                let first = if kind == "ActorTestModel" {
                    self.actor
                } else {
                    self.post
                };
                json!({"type": kind, "id": id - first + 1})
            }
            _ => Value::Null,
        }
    }

    fn reference(&self, reference: &ModelRef) -> Value {
        self.host(Some(&reference.kind), Some(key(&reference.id)))
    }

    /// The rendered thread with relative ids.
    fn thread(&self, nodes: &[Value]) -> Vec<Value> {
        nodes
            .iter()
            .map(|node| {
                let mut node = node.clone();
                node["id"] = self.comment(node["id"].as_i64());
                node["parent_id"] = self.comment(node["parent_id"].as_i64());
                if let Some(id) = node["author"]["id"].as_i64() {
                    node["author"]["id"] = json!(id - self.actor + 1);
                }
                if let Some(history) = node.get_mut("history").and_then(Value::as_array_mut) {
                    for revision in history {
                        if let Some(id) = revision["editor"]["id"].as_i64() {
                            revision["editor"]["id"] = json!(id - self.actor + 1);
                        }
                    }
                }
                if let Some(replies) = node.get("replies").and_then(Value::as_array).cloned() {
                    node["replies"] = Value::Array(self.thread(&replies));
                }
                node
            })
            .collect()
    }

    fn ids(&self, nodes: &[CommentNode]) -> Value {
        nodes.iter().map(|node| self.comment(Some(node.id))).collect()
    }

    fn tree(&self, nodes: &[CommentNode]) -> Value {
        nodes
            .iter()
            .map(|node| {
                json!({
                    "id": self.comment(Some(node.id)),
                    "replies": node.replies.as_ref().map(|replies| self.tree(replies)),
                })
            })
            .collect()
    }

    fn event(&self, event: &Value) -> Value {
        let mut event = event.clone();
        if let Some(id) = event.get("comment").and_then(Value::as_i64) {
            event["comment"] = self.comment(Some(id));
        }
        for field in ["mentionable", "from", "to"] {
            if let (Some(kind), Some(id)) = (
                event[field]["type"].as_str().map(str::to_owned),
                event[field]["id"].as_i64(),
            ) {
                event[field] = self.host(Some(&kind), Some(id));
            }
        }
        event
    }
}

fn iso(moment: Option<laravel::time::Timestamp>) -> Value {
    moment.map_or(Value::Null, |moment| {
        json!(moment.strftime("%Y-%m-%dT%H:%M:%S+00:00").to_string())
    })
}

async fn mention_rows(ids: &Relative) -> laravel::Result<Vec<Value>> {
    Ok(comments_for_rust_laravel::CommentMention::query()
        .order_by(comments_for_rust_laravel::CommentMention::id.asc())
        .get()
        .await?
        .into_iter()
        .map(|mention| {
            json!({
                "comment": ids.comment(Some(mention.comment_id)),
                "handle": mention.handle,
                "mentionable": ids.host(mention.mentionable_type.as_deref(), mention.mentionable_id),
                "notified": mention.notified_at.is_some(),
            })
        })
        .collect())
}

async fn render(nodes: &[CommentNode]) -> Result<Vec<Value>, CommentsError> {
    CommentResource::new()
        .with_author()
        .with_likes(None)
        .with_history(true)
        .collection(nodes)
        .await
}

async fn find(id: i64) -> laravel::Result<Comment> {
    Comment::query()
        .filter(Comment::id.eq(id))
        .first()
        .await?
        .ok_or_else(|| laravel::Error::msg("the comment is gone"))
}

#[laravel::test(app = create_wire)]
// The scenario mirrors the PHP twin's fixture test step by step.
#[allow(clippy::too_many_lines, clippy::similar_names)]
async fn the_wire_matches_the_php_twin(app: Application) -> laravel::Result<()> {
    common::clear_events();
    let mut second = 0;
    let mut tick = |app: &Application| -> laravel::Result<()> {
        app.travel_to(format!("2026-01-01T00:00:{second:02}Z").parse::<laravel::time::Timestamp>()?);
        second += 1;
        Ok(())
    };
    tick(&app)?;
    let api = comments().await?;
    let (ada, bob, cy) = (common::actor().await?, common::actor().await?, common::actor().await?);
    let (post_one, post_two) = (common::post().await?, common::post().await?);
    let (one, two) = (r(&post_one), r(&post_two));
    if let Ok(mut people) = common::PEOPLE.lock() {
        people.insert(
            "team".to_owned(),
            Mentioned::Group(vec![r(&ada), r(&bob), r(&cy), r(&bob)]),
        );
        people.insert("ada".to_owned(), Mentioned::Model(r(&ada)));
        people.insert("bob".to_owned(), Mentioned::Model(r(&bob)));
        people.insert("cy".to_owned(), Mentioned::Model(r(&cy)));
    }
    let mut errors = Map::new();

    let root = on(one.clone())
        .by(r(&ada))
        .body("  Hello @bob and @nobody, meet @team.  ")
        .post()
        .await?;
    let ids = Relative {
        comment: root.id,
        actor: ada.id,
        post: post_one.id,
    };
    tick(&app)?;
    let reply = on(one.clone())
        .by(r(&bob))
        .body("Thanks @ada.")
        .reply(&root)
        .post()
        .await?;
    tick(&app)?;
    let grand_reply = on(one.clone()).by(r(&cy)).body("Agreed!").reply(&reply).post().await?;
    tick(&app)?;
    let private = on(one.clone())
        .by(r(&ada))
        .body("Private note")
        .visible(false)
        .post()
        .await?;
    tick(&app)?;
    let meta = on(one.clone())
        .by(r(&cy))
        .body("With meta")
        .meta(Meta::from_value(json!({"tickets": {"role": "agent"}})))
        .meta(Meta::from_value(
            json!({"tickets": {"role": "agent", "n": 5, "flag": true}, "x": null}),
        ))
        .post()
        .await?;
    tick(&app)?;

    let held = with(
        |c| c.require_approval = true,
        on(one.clone()).by(r(&bob)).body("Needs review @cy").post(),
    )
    .await?;
    tick(&app)?;
    api.approve(&held).await?;
    tick(&app)?;
    let mentions_before_edits = mention_rows(&ids).await?;

    let free = on(one.clone()).by(r(&cy)).body("Get FREE stuff").post().await?;
    tick(&app)?;
    with(
        |c| c.blocklist_action = "hidden".to_owned(),
        on(two.clone()).by(r(&cy)).body("this is spam").post(),
    )
    .await?;
    tick(&app)?;
    let (rejected, blocklisted) = with(|c| c.blocklist_action = "reject".to_owned(), async {
        let rejected = error_of(on(one.clone()).by(r(&cy)).body("more spam").post().await);
        let blocklisted = json!({
            "so much spam": api.blocklisted("  so much spam ").await?,
            "clean": api.blocklisted("clean").await?,
        });
        Ok::<_, CommentsError>((rejected, blocklisted))
    })
    .await?;
    errors.insert("rejected".to_owned(), json!(rejected));

    let root = api.update(&root, "Hello again @bob", Some(r(&ada))).await?;
    tick(&app)?;
    let root = api.update(&root, "Hello once more @cy", Some(r(&bob))).await?;
    tick(&app)?;
    let root = api.update(&root, "Hello once more @cy", Some(r(&bob))).await?;
    tick(&app)?;
    let reply = api.update(&reply, "Thanks, free stuff", None).await?;
    tick(&app)?;
    let reply = api.approve(&reply).await?;
    tick(&app)?;
    api.hide(&free).await?;
    tick(&app)?;

    let reply = api.lock_thread(&reply).await?;
    tick(&app)?;
    let reply = api.lock_thread(&reply).await?;
    errors.insert(
        "reply_in_locked_thread".to_owned(),
        json!(error_of(
            on(one.clone()).by(r(&ada)).body("No").reply(&grand_reply).post().await
        )),
    );
    errors.insert(
        "edit_in_locked_thread".to_owned(),
        json!(error_of(api.update(&grand_reply, "No", None).await)),
    );
    let thread_locked = json!({
        "root": api.is_thread_locked(&root).await?,
        "reply": api.is_thread_locked(&reply).await?,
        "grand_reply": api.is_thread_locked(&grand_reply).await?,
    });
    let reply = api.unlock_thread(&reply).await?;
    tick(&app)?;
    let _reply = api.unlock_thread(&reply).await?;
    api.lock(&two).await?;
    api.lock(&two).await?;
    let subject_locked = json!({"one": api.is_locked(&one).await?, "two": api.is_locked(&two).await?});
    errors.insert(
        "write_on_locked_subject".to_owned(),
        json!(error_of(on(two.clone()).by(r(&ada)).body("No").post().await)),
    );
    api.unlock(&two).await?;

    errors.insert(
        "empty".to_owned(),
        json!(error_of(on(one.clone()).body(" \n\t ").post().await)),
    );
    let (too_long, ten_multibyte) = with(|c| c.max_length = "10".to_owned(), async {
        let too_long = error_of(on(one.clone()).body("eleven chars").post().await);
        let ten = on(two.clone()).by(r(&ada)).body("ščťžýáíéúô").post().await?;
        Ok::<_, CommentsError>((too_long, ten))
    })
    .await?;
    errors.insert("too_long".to_owned(), json!(too_long));
    tick(&app)?;
    let too_deep = with(
        |c| c.max_depth = "3".to_owned(),
        on(one.clone()).body("Too deep").reply(&grand_reply).post(),
    )
    .await;
    errors.insert("too_deep".to_owned(), json!(error_of(too_deep)));
    errors.insert(
        "foreign_parent".to_owned(),
        json!(error_of(on(two.clone()).body("Wrong").reply(&root).post().await)),
    );
    errors.insert(
        "same_subject".to_owned(),
        json!(error_of(api.transfer(&one, &one).await)),
    );
    errors.insert(
        "meta_path".to_owned(),
        json!(error_of(for_subject(&one).where_meta("a.0", "x").get().await)),
    );

    let liked = likes_as(&bob).like(&root).await?;
    likes_as(&cy).like(&root).await?;
    api.delete(&grand_reply).await?;
    tick(&app)?;
    let private = api.delete(&private).await?;
    tick(&app)?;
    api.restore(&private).await?;
    tick(&app)?;

    let mut threads = Map::new();
    let removed = post_one.threaded_comments().get().await?;
    threads.insert("remove".to_owned(), Value::Array(ids.thread(&render(&removed).await?)));
    let placeholders = with(|c| c.deleted_comments = "placeholder".to_owned(), async {
        let nodes = post_one.threaded_comments().get().await?;
        render(&nodes).await
    })
    .await?;
    threads.insert("placeholder".to_owned(), Value::Array(ids.thread(&placeholders)));

    let latest = with(|c| c.order = "latest".to_owned(), async {
        post_one.approved_comments().get().await
    })
    .await?;
    // The order is read when the query is built, as PHP reads it when the relation is.
    let oldest = with(|c| c.order = "oldest".to_owned(), async {
        post_one.approved_comments().get().await
    })
    .await?;
    let queries = json!({
        "latest": ids.ids(&latest),
        "oldest": ids.ids(&oldest),
        "for_one": ids.ids(&for_subject(&one).oldest().get().await?),
        "pending": ids.ids(&for_subject(&one).pending().get().await?),
        "hidden": ids.ids(&query().hidden().oldest().get().await?),
        "visible": ids.ids(&for_subject(&one).visible().oldest().get().await?),
        "by_cy": ids.ids(&by_author(&r(&cy)).newest().get().await?),
        "roots_with_deleted": ids.ids(&for_subject(&one).roots_only().with_deleted().oldest().get().await?),
        "meta_role": ids.ids(&query().where_meta("tickets.role", "agent").get().await?),
        "meta_number": ids.ids(&query().where_meta("tickets.n", 5).get().await?),
        "meta_flag": ids.ids(&query().where_meta("tickets.flag", true).get().await?),
        "meta_missing": ids.ids(&for_subject(&one).where_meta_missing("tickets.role").oldest().get().await?),
        "meta_null_present": ids.ids(&for_subject(&one).where_meta_missing("x").oldest().get().await?),
        "most_liked": ids.ids(&for_subject(&one).roots_only().order_by_likes_desc().oldest().get().await?),
        "moderation_tree": ids.tree(&for_subject(&one).roots_only().with_replies().oldest().get().await?),
        "public_tree": ids.tree(&for_subject(&one).roots_only().with_replies().visible().oldest().get().await?),
        "deleted_tree": ids.tree(&for_subject(&one).roots_only().with_deleted().with_replies().oldest().get().await?),
        "count_for_one": for_subject(&one).count().await?,
    });

    let with_counts: Vec<(i64, i64)> = db::table("posts")
        .select(("posts.id", scopes::comment_count::<Post>().alias("comments_count")))
        .order_by(col("posts.id").asc())
        .get()
        .await?;
    let counts = json!({
        "one": post_one.comment_count().await?,
        "two": post_two.comment_count().await?,
        "with_counts": with_counts.iter().map(|(_, count)| *count).collect::<Vec<_>>(),
    });

    let comment = find(root.id).await?;
    let stored_meta = find(meta.id).await?;
    let history: Vec<Value> = api
        .history(&comment)
        .await?
        .into_iter()
        .map(|revision| {
            json!({
                "revision": revision.revision,
                "body": revision.body,
                "editor": revision.editor().map_or(Value::Null, |editor| ids.reference(&editor)),
            })
        })
        .collect();
    let models = json!({
        "is_placeholder": find(grand_reply.id).await?.is_placeholder(),
        "meta": stored_meta.meta_all(),
        "meta_value": stored_meta.meta_value("tickets.role"),
        "meta_default": stored_meta.meta_or("tickets.missing", json!("none")),
        "has_meta_null": stored_meta.has_meta("x"),
        "has_meta_missing": stored_meta.has_meta("y"),
        "history": history,
        "multibyte": ten_multibyte.comment,
    });

    tick(&app)?;
    let approved_all = for_subject(&one).pending().approve_all().await?;
    tick(&app)?;
    let hidden_all = for_subject(&two).hide_all().await?;
    tick(&app)?;
    let moved = api.transfer(&one, &two).await?;
    let after_transfer = json!({
        "approved_all": approved_all,
        "hidden_all": hidden_all,
        "moved": moved,
        "moved_again": api.transfer(&one, &two).await?,
        "two_count": for_subject(&two).count().await?,
        "two_with_deleted": for_subject(&two).with_deleted().count().await?,
    });

    let rows: Vec<Value> = Comment::query()
        .order_by(Comment::id.asc())
        .get()
        .await?
        .into_iter()
        .map(|comment| {
            json!({
                "id": ids.comment(Some(comment.id)),
                "visible": comment.visible,
                "status": comment.status.as_str(),
                "parent_id": ids.comment(comment.parent_id),
                "actor": ids.host(comment.actor_type.as_deref(), comment.actor_id),
                "commentable": ids.host(Some(&comment.commentable_type), Some(comment.commentable_id)),
                "comment": comment.comment,
                "locked": comment.locked_at.is_some(),
                "meta": comment.meta,
                "created_at": iso(comment.created_at),
                "updated_at": iso(comment.updated_at),
                "deleted": comment.deleted_at.is_some(),
            })
        })
        .collect();

    assert!(liked);
    let events: Vec<Value> = common::recorded().iter().map(|event| ids.event(event)).collect();

    assert_golden(
        "contract/wire.json",
        &json!({
            "errors": errors,
            "blocklisted": blocklisted,
            "locks": {"thread": thread_locked, "subject": subject_locked},
            "threads": threads,
            "queries": queries,
            "counts": counts,
            "models": models,
            "after_transfer": after_transfer,
            "rows": rows,
            "mentions": {"before_edits": mentions_before_edits, "after": mention_rows(&ids).await?},
            "events": events,
        }),
    )
}
