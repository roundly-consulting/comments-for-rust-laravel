use package_toolkit_for_rust_laravel::async_trait;
use package_toolkit_for_rust_laravel::reference::ModelRef;

use crate::builder::CommentBuilder;
use crate::data::WriteComment;
use crate::error::CommentsError;
use crate::models::{Comment, CommentLock, CommentRevision};
use crate::query::CommentQuery;

/// Everything the package offers an application (the PHP `Comments` facade). Resolve it with
/// [`comments()`](crate::comments); a test swaps in [`CommentsFake`](crate::CommentsFake).
#[async_trait]
pub trait CommentsApi: Send + Sync {
    /// Writes a comment or a reply; see [`actions::WriteComment`](crate::actions::WriteComment).
    async fn write(&self, comment: WriteComment) -> Result<Comment, CommentsError>;

    /// Edits a comment's body; with `COMMENTS_EDIT_HISTORY` on, the replaced body is kept as a
    /// revision naming `editor`. See [`actions::UpdateComment`](crate::actions::UpdateComment).
    async fn update(&self, comment: &Comment, body: &str, editor: Option<ModelRef>) -> Result<Comment, CommentsError>;

    /// A comment's edit history, oldest edit first (empty while edit history is off or it was
    /// never edited).
    async fn history(&self, comment: &Comment) -> Result<Vec<CommentRevision>, CommentsError>;

    /// Deletes a comment (soft); the comment as saved.
    async fn delete(&self, comment: &Comment) -> Result<Comment, CommentsError>;

    /// Restores a deleted comment.
    async fn restore(&self, comment: &Comment) -> Result<Comment, CommentsError>;

    /// Approves a comment and notifies its mentions.
    async fn approve(&self, comment: &Comment) -> Result<Comment, CommentsError>;

    /// Hides a comment.
    async fn hide(&self, comment: &Comment) -> Result<Comment, CommentsError>;

    /// Locks a subject against new and edited comments.
    async fn lock(&self, subject: &ModelRef) -> Result<CommentLock, CommentsError>;

    /// Unlocks a subject.
    async fn unlock(&self, subject: &ModelRef) -> Result<(), CommentsError>;

    /// Whether a subject is locked against new and edited comments.
    async fn is_locked(&self, subject: &ModelRef) -> Result<bool, CommentsError>;

    /// Locks the thread under a comment: no new replies anywhere below it, no edits in it.
    async fn lock_thread(&self, comment: &Comment) -> Result<Comment, CommentsError>;

    /// Unlocks the thread under a comment.
    async fn unlock_thread(&self, comment: &Comment) -> Result<Comment, CommentsError>;

    /// Whether a comment sits in a locked thread: it, or an ancestor, is thread-locked.
    async fn is_thread_locked(&self, comment: &Comment) -> Result<bool, CommentsError>;

    /// Whether `body` matches the blocklist, checked as posting checks it (trimmed). A read: it
    /// never rejects, whatever `COMMENTS_BLOCKLIST_ACTION` says.
    async fn blocklisted(&self, body: &str) -> Result<bool, CommentsError>;

    /// Moves every comment of `from` (roots, replies, held and deleted ones) onto `to`; how many
    /// moved. See [`actions::TransferComments`](crate::actions::TransferComments).
    async fn transfer(&self, from: &ModelRef, to: &ModelRef) -> Result<u64, CommentsError>;

    /// A fluent comment on `commentable`, posted through this API. The manager and the fake
    /// return one bound to themselves ([`CommentBuilder::via`]); this default posts through
    /// [`comments()`](crate::comments).
    fn on(&self, commentable: ModelRef) -> CommentBuilder {
        CommentBuilder::new(commentable)
    }

    /// A site-wide read and moderation query: every comment, on every subject. Its bulk actions
    /// go through this API in the manager and the fake ([`CommentQuery::via`]); this default goes
    /// through [`comments()`](crate::comments).
    fn query(&self) -> CommentQuery {
        CommentQuery::new()
    }

    /// A read and moderation query on `subject`'s comments, as [`query`](Self::query).
    fn for_subject(&self, subject: &ModelRef) -> CommentQuery {
        self.query().for_subject(subject)
    }

    /// A read and moderation query on `author`'s comments, as [`query`](Self::query).
    fn by_author(&self, author: &ModelRef) -> CommentQuery {
        self.query().by_author(author)
    }
}
