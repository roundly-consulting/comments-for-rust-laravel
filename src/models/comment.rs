use laravel::db::{Condition, col};
use laravel::model::{Faker, IntoCreate, create, factory, model};
use laravel::time::Timestamp;
use package_toolkit_for_rust_laravel::reference::{ModelRef, RefKey};
use serde_json::Value;

use crate::config::CommentsConfig;
use crate::data::Meta;
use crate::enums::CommentStatus;
use crate::error::CommentsError;
use crate::models::{CommentMention, CommentRevision};
use crate::support::keys::{self, HostKey};

/// A comment on a host model, or a reply to one (`parent_id` set): who wrote it, what about, its
/// text, its moderation status and public visibility, its thread lock and its metadata.
///
/// Soft-deleted like the PHP twin's: `Comment::query()` sees every row, [`Comment::kept`] is the
/// live-rows filter every package read applies. The generated `delete()` removes the row for
/// good (the PHP `forceDelete()`); [`comments()`](crate::comments)`.delete()` trashes it.
///
/// Stored under the morph name `comment`: likes, reports and media rows point at it with it.
#[model(morph = "comment")]
pub struct Comment {
    /// The key.
    pub id: i64,
    /// Shown to the public once approved.
    #[default]
    pub visible: bool,
    /// Where it is in moderation.
    #[default]
    pub status: CommentStatus,
    /// The comment it replies to.
    pub parent_id: Option<i64>,
    /// The author's morph name (`None`: a guest).
    pub actor_type: Option<String>,
    /// The author's key.
    pub actor_id: Option<HostKey>,
    /// The subject's morph name.
    pub commentable_type: String,
    /// The subject's key.
    pub commentable_id: HostKey,
    /// The text, trimmed.
    pub comment: String,
    /// When its thread was locked.
    pub locked_at: Option<Timestamp>,
    /// When it was written.
    pub created_at: Option<Timestamp>,
    /// When it last changed.
    pub updated_at: Option<Timestamp>,
    /// When it was deleted (soft).
    pub deleted_at: Option<Timestamp>,
    /// Free-form metadata.
    pub meta: Option<Meta>,
}

impl Comment {
    /// Live rows: `deleted_at IS NULL` (the PHP `SoftDeletes` scope).
    #[must_use]
    pub fn kept() -> Condition {
        col("comments.deleted_at").is_null()
    }

    /// Deleted rows only (the PHP `onlyTrashed()`).
    #[must_use]
    pub fn only_trashed() -> Condition {
        col("comments.deleted_at").is_not_null()
    }

    /// Approved comments (the PHP `approved` scope).
    #[must_use]
    pub fn approved() -> Condition {
        Self::status.eq(CommentStatus::Approved)
    }

    /// Pending comments.
    #[must_use]
    pub fn pending() -> Condition {
        Self::status.eq(CommentStatus::Pending)
    }

    /// Hidden comments.
    #[must_use]
    pub fn hidden() -> Condition {
        Self::status.eq(CommentStatus::Hidden)
    }

    /// What the public sees: `visible` and approved.
    #[must_use]
    pub fn public() -> Condition {
        Self::visible.eq(true) & Self::status.eq(CommentStatus::Approved)
    }

    /// Top-level comments (the PHP `roots` scope).
    #[must_use]
    pub fn roots() -> Condition {
        Self::parent_id.is_null()
    }

    /// On `subject`.
    ///
    /// # Errors
    ///
    /// [`CommentsError::UnsupportedKey`] for a subject key this build doesn't store ([`HostKey`]).
    pub fn on(subject: &ModelRef) -> Result<Condition, CommentsError> {
        let id = keys::key_of(subject)?;
        Ok(Self::commentable_type.eq(subject.kind.clone()) & Self::commentable_id.eq(id))
    }

    /// Written by `author`.
    ///
    /// # Errors
    ///
    /// [`CommentsError::UnsupportedKey`] for an author key this build doesn't store.
    pub fn by(author: &ModelRef) -> Result<Condition, CommentsError> {
        let id = keys::key_of(author)?;
        Ok(Self::actor_type.eq(Some(author.kind.clone())) & Self::actor_id.eq(Some(id)))
    }

    /// Replies to the comment keyed `parent`.
    #[must_use]
    pub fn replying_to(parent: i64) -> Condition {
        Self::parent_id.eq(Some(parent))
    }

    /// The subject.
    #[must_use]
    pub fn commentable(&self) -> ModelRef {
        ModelRef::new(self.commentable_type.clone(), keys::to_ref(&self.commentable_id))
    }

    /// The author (`None`: a guest).
    #[must_use]
    pub fn actor(&self) -> Option<ModelRef> {
        keys::stored(self.actor_type.as_ref(), self.actor_id.as_ref())
    }

    /// This comment as a host-model reference (`comment`, its key): what likes, reports and the
    /// media library store.
    #[must_use]
    pub fn model_ref(&self) -> ModelRef {
        ModelRef::new(<Self as laravel::model::Model>::META.morph, RefKey::Int(self.id))
    }

    /// Whether it was deleted (soft).
    #[must_use]
    pub fn trashed(&self) -> bool {
        self.deleted_at.is_some()
    }

    /// Whether it renders as a placeholder: deleted, with `COMMENTS_DELETED_COMMENTS=placeholder`.
    /// A placeholder keeps its place (and its replies) in the thread, but its body, author,
    /// attachments, likes and history never show.
    #[must_use]
    pub fn is_placeholder(&self) -> bool {
        self.trashed() && CommentsConfig::current().placeholders()
    }

    /// Whether it carries a thread lock itself; [`CommentsApi::is_thread_locked`](crate::CommentsApi::is_thread_locked)
    /// also answers for a lock on an ancestor.
    #[must_use]
    pub fn is_locked(&self) -> bool {
        self.locked_at.is_some()
    }

    /// Whether it is pending.
    #[must_use]
    pub fn is_pending(&self) -> bool {
        self.status.is_pending()
    }

    /// Whether it is approved.
    #[must_use]
    pub fn is_approved(&self) -> bool {
        self.status.is_approved()
    }

    /// Whether it is hidden.
    #[must_use]
    pub fn is_hidden(&self) -> bool {
        self.status.is_hidden()
    }

    /// Its whole metadata (empty when it has none).
    #[must_use]
    pub fn meta_all(&self) -> Meta {
        self.meta.clone().unwrap_or_default()
    }

    /// One metadata value by dot-notation path (`tickets.role`), `None` when the path is absent.
    #[must_use]
    pub fn meta_value(&self, path: &str) -> Option<&Value> {
        self.meta.as_ref()?.get(path)
    }

    /// One metadata value by dot-notation path, `default` when the path is absent.
    #[must_use]
    pub fn meta_or(&self, path: &str, default: Value) -> Value {
        self.meta_value(path).cloned().unwrap_or(default)
    }

    /// Whether the metadata holds the dot-notation path; a key holding `null` counts, the same
    /// rule [`CommentQuery::where_meta_missing`](crate::CommentQuery::where_meta_missing) applies in
    /// SQL.
    #[must_use]
    pub fn has_meta(&self, path: &str) -> bool {
        self.meta.as_ref().is_some_and(|meta| meta.has(path))
    }

    /// The comment it replies to (deleted ones included).
    ///
    /// # Errors
    ///
    /// A database error.
    pub async fn parent(&self) -> Result<Option<Self>, CommentsError> {
        match self.parent_id {
            Some(parent) => Ok(Self::query().filter(Self::id.eq(parent)).first().await?),
            None => Ok(None),
        }
    }

    /// Its live replies, oldest first.
    ///
    /// # Errors
    ///
    /// A database error.
    pub async fn replies(&self) -> Result<Vec<Self>, CommentsError> {
        Ok(Self::query()
            .filter(Self::replying_to(self.id) & Self::kept())
            .order_by(Self::created_at.asc())
            .order_by(Self::id.asc())
            .get()
            .await?)
    }

    /// Its stored `@mentions`, in order.
    ///
    /// # Errors
    ///
    /// A database error.
    pub async fn mentions(&self) -> Result<Vec<CommentMention>, CommentsError> {
        Ok(CommentMention::query()
            .filter(CommentMention::comment_id.eq(self.id))
            .order_by(CommentMention::id.asc())
            .get()
            .await?)
    }

    /// Its edit history, oldest edit first: each revision holds the body that edit replaced.
    ///
    /// # Errors
    ///
    /// A database error.
    pub async fn revisions(&self) -> Result<Vec<CommentRevision>, CommentsError> {
        Ok(CommentRevision::query()
            .filter(CommentRevision::comment_id.eq(self.id))
            .order_by(CommentRevision::revision.asc())
            .get()
            .await?)
    }

    /// Locks the thread under this comment (the PHP `lockReplies()`); see
    /// [`CommentsApi::lock_thread`](crate::CommentsApi::lock_thread).
    ///
    /// # Errors
    ///
    /// See [`CommentsApi::lock_thread`](crate::CommentsApi::lock_thread).
    pub async fn lock_replies(&self) -> Result<Self, CommentsError> {
        crate::comments().await?.lock_thread(self).await
    }

    /// Unlocks the thread under this comment (the PHP `unlockReplies()`).
    ///
    /// # Errors
    ///
    /// See [`CommentsApi::unlock_thread`](crate::CommentsApi::unlock_thread).
    pub async fn unlock_replies(&self) -> Result<Self, CommentsError> {
        crate::comments().await?.unlock_thread(self).await
    }
}

/// Builds comments: approved, visible, a sentence long (the PHP `CommentFactory`). Give it a
/// subject with [`on`](Self::on) or [`reply`](Self::reply); without one it lands on `user#<n>`,
/// a subject no table holds.
#[factory(Comment)]
pub struct CommentFactory;

impl CommentFactory {
    fn definition(fake: &mut Faker) -> impl IntoCreate<Comment> {
        create!(Comment {
            visible: true,
            status: CommentStatus::Approved,
            comment: fake.sentence(),
            commentable_type: "user",
            commentable_id: super::fake_key(fake),
        })
    }

    /// Pending.
    #[must_use]
    pub fn pending(self) -> Self {
        self.state(|comment, _| comment.status(CommentStatus::Pending))
    }

    /// Hidden.
    #[must_use]
    pub fn hidden(self) -> Self {
        self.state(|comment, _| comment.status(CommentStatus::Hidden))
    }

    /// With its thread locked now.
    #[must_use]
    pub fn locked(self) -> Self {
        self.state(|comment, _| comment.locked_at(Some(crate::actions::now())))
    }

    /// With `meta`.
    #[must_use]
    pub fn meta(self, meta: Meta) -> Self {
        self.state(move |comment, _| comment.meta(Some(meta.clone())))
    }

    /// On `subject`.
    ///
    /// # Panics
    ///
    /// When the reference has a non-integer key (the comments columns hold integers).
    #[must_use]
    pub fn on(self, subject: &ModelRef) -> Self {
        let (kind, id) = super::parts(subject);
        self.state(move |comment, _| comment.commentable_type(kind.clone()).commentable_id(id))
    }

    /// A reply to `parent`, on its subject.
    #[must_use]
    pub fn reply(self, parent: &Comment) -> Self {
        let (id, kind, subject) = (parent.id, parent.commentable_type.clone(), parent.commentable_id);
        self.state(move |comment, _| {
            comment
                .parent_id(Some(id))
                .commentable_type(kind.clone())
                .commentable_id(subject)
        })
    }

    /// Written by `author`.
    ///
    /// # Panics
    ///
    /// When the reference has a non-integer key.
    #[must_use]
    pub fn by(self, author: &ModelRef) -> Self {
        let (kind, id) = super::parts(author);
        self.state(move |comment, _| comment.actor_type(Some(kind.clone())).actor_id(Some(id)))
    }
}
