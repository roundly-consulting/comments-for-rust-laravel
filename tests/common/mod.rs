//! Host fixtures with the PHP contract scenario's morph names (`ActorTestModel`, `PostTestModel`),
//! a mention resolver the tests fill, and the test application (the media library with comments
//! registered, likes, reports and the comments provider).

#![allow(dead_code, missing_docs)]

use std::collections::HashMap;
use std::sync::{Arc, LazyLock, Mutex};

use approvals_for_rust_laravel::ApprovalsServiceProvider;
use comments_for_rust_laravel::events::{
    CommentApproved, CommentCreated, CommentDeleted, CommentHidden, CommentMentioned, CommentThreadLocked,
    CommentThreadUnlocked, CommentUpdated, CommentsTransferred,
};
use comments_for_rust_laravel::{
    Comment, CommentsServiceProvider, GivesComments, HasComments, MentionResolver, Mentioned,
};
use laravel::foundation::ApplicationBuilder;
use laravel::model::{create, model};
use laravel::testing::prelude::*;
use likes_for_rust_laravel::{GivesLikes, LikesServiceProvider};
use media_library_for_rust_laravel::MediaLibraryServiceProvider;
use package_toolkit_for_rust_laravel::async_trait;
use package_toolkit_for_rust_laravel::reference::ModelRef;
use reports_for_rust_laravel::ReportsServiceProvider;
use serde_json::{Value, json};

laravel::db::migrations!(pub fn fixture_migrations = "tests/migrations");

pub const DIR: &str = env!("CARGO_MANIFEST_DIR");

#[model(table = "actors", morph = "ActorTestModel")]
pub struct Actor {
    pub id: i64,
}

impl GivesComments for Actor {}
impl GivesLikes for Actor {}

#[model(table = "posts", morph = "PostTestModel")]
pub struct Post {
    pub id: i64,
}

impl HasComments for Post {}

pub fn on_sqlite() -> bool {
    std::env::var("DB_CONNECTION").map_or(true, |connection| connection == "sqlite")
}

/// Who each handle mentions, filled by a test.
pub static PEOPLE: LazyLock<Mutex<HashMap<String, Mentioned>>> = LazyLock::new(Mutex::default);

/// Resolves handles from [`PEOPLE`].
pub struct People;

#[async_trait]
impl MentionResolver for People {
    async fn resolve(&self, handle: &str) -> laravel::Result<Mentioned> {
        Ok(PEOPLE
            .lock()
            .ok()
            .and_then(|people| people.get(handle).cloned())
            .unwrap_or(Mentioned::Nobody))
    }
}

/// The providers around the comments one.
pub fn base(envs: &[(&str, &str)]) -> ApplicationBuilder {
    testing_for_rust_laravel::app::configure(DIR, MediaLibraryServiceProvider::default().model::<Comment>())
        .with_providers(|providers| {
            providers.add(ApprovalsServiceProvider::new());
            providers.add(LikesServiceProvider);
            providers.add(ReportsServiceProvider::new().reportable::<Comment>());
        })
        .with_envs(environment(envs))
        .with_migrations(fixture_migrations())
        .refresh_database()
}

/// The test application with extra environment.
pub fn configure_with(envs: &[(&str, &str)]) -> ApplicationBuilder {
    base(envs).with_providers(|providers| {
        providers.add(CommentsServiceProvider);
    })
}

/// The database (in-memory SQLite unless the CI leg says otherwise), the `sync` queue, and `envs`.
pub fn environment(envs: &[(&str, &str)]) -> Vec<(String, String)> {
    let mut all = vec![
        (
            "DB_CONNECTION".to_owned(),
            std::env::var("DB_CONNECTION").unwrap_or_else(|_| "sqlite".to_owned()),
        ),
        (
            "DATABASE_URL".to_owned(),
            std::env::var("DATABASE_URL").unwrap_or_else(|_| "sqlite::memory:".to_owned()),
        ),
        ("QUEUE_CONNECTION".to_owned(), "sync".to_owned()),
    ];
    all.extend(envs.iter().map(|(key, value)| ((*key).to_owned(), (*value).to_owned())));
    all
}

pub fn configure() -> ApplicationBuilder {
    configure_with(&[])
}

pub fn create() -> Application {
    configure().create()
}

pub fn create_with(envs: &[(&str, &str)]) -> Application {
    configure_with(envs).create()
}

/// The application with the [`People`] resolver bound.
pub fn create_with_people() -> Application {
    configure()
        .with_services(|app| {
            app.instance_as(Arc::new(People) as Arc<dyn MentionResolver>);
        })
        .create()
}

pub fn r<M: laravel::model::Model<Key = i64>>(model: &M) -> ModelRef {
    ModelRef::new(M::META.morph, *M::META.key.get(model))
}

pub async fn actor() -> laravel::Result<Actor> {
    create!(Actor {}).await
}

pub async fn post() -> laravel::Result<Post> {
    create!(Post {}).await
}

/// JSON as PHP's `JSON_PRETTY_PRINT` writes it (four spaces), with the trailing newline.
pub fn php_json(value: &Value) -> String {
    let mut out = Vec::new();
    let formatter = serde_json::ser::PrettyFormatter::with_indent(b"    ");
    let mut serializer = serde_json::Serializer::with_formatter(&mut out, formatter);
    serde::Serialize::serialize(value, &mut serializer).expect("serializes");
    String::from_utf8(out).expect("utf-8") + "\n"
}

/// The events the recording application dispatched, in order (one recording test per binary).
pub static EVENTS: LazyLock<Mutex<Vec<Value>>> = LazyLock::new(Mutex::default);

fn push(value: Value) {
    if let Ok(mut events) = EVENTS.lock() {
        events.push(value);
    }
}

pub fn recorded() -> Vec<Value> {
    EVENTS.lock().map_or_else(|_| Vec::new(), |events| events.clone())
}

pub fn clear_events() {
    if let Ok(mut events) = EVENTS.lock() {
        events.clear();
    }
}

fn comment_event(name: &str, comment: &Comment) -> Value {
    json!({"event": name, "comment": comment.id, "status": comment.status.as_str()})
}

/// Records every package event into [`EVENTS`] with absolute ids, as the PHP contract scenario's
/// listeners do.
pub fn recording(builder: ApplicationBuilder) -> ApplicationBuilder {
    macro_rules! record {
        ($events:ident, $event:ty, |$e:ident| $value:expr) => {{
            $events.listen(async |$e: laravel::event::Event<$event>| {
                push($value);
                Ok::<(), laravel::Error>(())
            });
        }};
    }
    builder.with_events(|events, _config| {
        record!(events, CommentCreated, |e| comment_event("CommentCreated", &e.comment));
        record!(events, CommentUpdated, |e| comment_event("CommentUpdated", &e.comment));
        record!(events, CommentApproved, |e| comment_event(
            "CommentApproved",
            &e.comment
        ));
        record!(events, CommentHidden, |e| comment_event("CommentHidden", &e.comment));
        record!(events, CommentDeleted, |e| comment_event("CommentDeleted", &e.comment));
        record!(events, CommentThreadLocked, |e| comment_event(
            "CommentThreadLocked",
            &e.comment
        ));
        record!(events, CommentThreadUnlocked, |e| comment_event(
            "CommentThreadUnlocked",
            &e.comment
        ));
        record!(events, CommentMentioned, |e| json!({
            "event": "CommentMentioned",
            "comment": e.mention.comment_id,
            "handle": e.mention.handle,
            "mentionable": e.mention.mentionable().map(|m| json!({"type": m.kind, "id": m.id})),
        }));
        record!(events, CommentsTransferred, |e| json!({
            "event": "CommentsTransferred",
            "from": {"type": e.from.kind, "id": e.from.id},
            "to": {"type": e.to.kind, "id": e.to.id},
            "count": e.count,
        }));
    })
}
