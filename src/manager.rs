use std::sync::Arc;

use package_toolkit_for_rust_laravel::async_trait;
use package_toolkit_for_rust_laravel::reference::ModelRef;

use crate::actions::{
    ApproveComment, DeleteComment, HideComment, LockSubject, LockThread, RestoreComment, TransferComments,
    UnlockSubject, UnlockThread, UpdateComment, WriteComment,
};
use crate::builder::CommentBuilder;
use crate::contract::CommentsApi;
use crate::data;
use crate::error::CommentsError;
use crate::models::{Comment, CommentLock, CommentRevision};
use crate::query::CommentQuery;
use crate::support::blocklist::Blocklist;
use crate::support::{ancestry, keys};

/// The package's API: thin methods that run an action each (the PHP `CommentsManager`).
#[derive(Debug, Clone, Copy, Default)]
pub struct CommentsManager;

#[async_trait]
impl CommentsApi for CommentsManager {
    async fn write(&self, comment: data::WriteComment) -> Result<Comment, CommentsError> {
        running()?;
        WriteComment::new().execute(comment).await
    }

    async fn update(&self, comment: &Comment, body: &str, editor: Option<ModelRef>) -> Result<Comment, CommentsError> {
        running()?;
        let mut input = data::UpdateComment::new(comment.clone(), body);
        input.editor = editor;
        UpdateComment::new().execute(input).await
    }

    async fn history(&self, comment: &Comment) -> Result<Vec<CommentRevision>, CommentsError> {
        running()?;
        comment.revisions().await
    }

    async fn delete(&self, comment: &Comment) -> Result<Comment, CommentsError> {
        running()?;
        DeleteComment::new().execute(comment).await
    }

    async fn restore(&self, comment: &Comment) -> Result<Comment, CommentsError> {
        running()?;
        RestoreComment::new().execute(comment).await
    }

    async fn approve(&self, comment: &Comment) -> Result<Comment, CommentsError> {
        running()?;
        ApproveComment::new().execute(comment).await
    }

    async fn hide(&self, comment: &Comment) -> Result<Comment, CommentsError> {
        running()?;
        HideComment::new().execute(comment).await
    }

    async fn lock(&self, subject: &ModelRef) -> Result<CommentLock, CommentsError> {
        running()?;
        LockSubject::new().execute(subject).await
    }

    async fn unlock(&self, subject: &ModelRef) -> Result<(), CommentsError> {
        running()?;
        UnlockSubject::new().execute(subject).await
    }

    async fn is_locked(&self, subject: &ModelRef) -> Result<bool, CommentsError> {
        running()?;
        let subject = keys::normalised(subject)?;
        ancestry::subject_locked(&subject.kind, keys::key_of(&subject)?).await
    }

    async fn lock_thread(&self, comment: &Comment) -> Result<Comment, CommentsError> {
        running()?;
        LockThread::new().execute(comment).await
    }

    async fn unlock_thread(&self, comment: &Comment) -> Result<Comment, CommentsError> {
        running()?;
        UnlockThread::new().execute(comment).await
    }

    async fn is_thread_locked(&self, comment: &Comment) -> Result<bool, CommentsError> {
        running()?;
        ancestry::thread_locked(comment).await
    }

    async fn blocklisted(&self, body: &str) -> Result<bool, CommentsError> {
        running()?;
        Ok(Blocklist::current()?.matches(crate::actions::validate::php_trim(body)))
    }

    async fn transfer(&self, from: &ModelRef, to: &ModelRef) -> Result<u64, CommentsError> {
        running()?;
        TransferComments::new().execute(from, to).await
    }

    fn on(&self, commentable: ModelRef) -> CommentBuilder {
        CommentBuilder::via(Arc::new(*self), commentable)
    }

    fn query(&self) -> CommentQuery {
        CommentQuery::via(Arc::new(*self))
    }

    fn for_subject(&self, subject: &ModelRef) -> CommentQuery {
        self.query().for_subject(subject)
    }

    fn by_author(&self, author: &ModelRef) -> CommentQuery {
        self.query().by_author(author)
    }
}

/// `Ok` inside a running application: every call reads config or the database, which would
/// otherwise panic outside one.
fn running() -> Result<(), CommentsError> {
    Ok(package_toolkit_for_rust_laravel::app::ensure_running(
        "CommentsManager",
    )?)
}
