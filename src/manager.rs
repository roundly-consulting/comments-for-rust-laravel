use package_toolkit_for_rust_laravel::async_trait;
use package_toolkit_for_rust_laravel::reference::ModelRef;

use crate::actions::{
    ApproveComment, DeleteComment, HideComment, LockSubject, LockThread, RestoreComment, TransferComments,
    UnlockSubject, UnlockThread, UpdateComment, WriteComment,
};
use crate::contract::CommentsApi;
use crate::data;
use crate::error::CommentsError;
use crate::models::{Comment, CommentLock, CommentRevision};
use crate::support::blocklist::Blocklist;
use crate::support::{ancestry, keys};

/// The package's API: thin methods that run an action each (the PHP `CommentsManager`).
#[derive(Debug, Clone, Copy, Default)]
pub struct CommentsManager;

#[async_trait]
impl CommentsApi for CommentsManager {
    async fn write(&self, comment: data::WriteComment) -> Result<Comment, CommentsError> {
        WriteComment::new().execute(comment).await
    }

    async fn update(&self, comment: &Comment, body: &str, editor: Option<ModelRef>) -> Result<Comment, CommentsError> {
        let mut input = data::UpdateComment::new(comment.clone(), body);
        input.editor = editor;
        UpdateComment::new().execute(input).await
    }

    async fn history(&self, comment: &Comment) -> Result<Vec<CommentRevision>, CommentsError> {
        comment.revisions().await
    }

    async fn delete(&self, comment: &Comment) -> Result<Comment, CommentsError> {
        DeleteComment::new().execute(comment).await
    }

    async fn restore(&self, comment: &Comment) -> Result<Comment, CommentsError> {
        RestoreComment::new().execute(comment).await
    }

    async fn approve(&self, comment: &Comment) -> Result<Comment, CommentsError> {
        ApproveComment::new().execute(comment).await
    }

    async fn hide(&self, comment: &Comment) -> Result<Comment, CommentsError> {
        HideComment::new().execute(comment).await
    }

    async fn lock(&self, subject: &ModelRef) -> Result<CommentLock, CommentsError> {
        LockSubject::new().execute(subject).await
    }

    async fn unlock(&self, subject: &ModelRef) -> Result<(), CommentsError> {
        UnlockSubject::new().execute(subject).await
    }

    async fn is_locked(&self, subject: &ModelRef) -> Result<bool, CommentsError> {
        let subject = keys::normalised(subject)?;
        ancestry::subject_locked(&subject.kind, keys::key_of(&subject)?).await
    }

    async fn lock_thread(&self, comment: &Comment) -> Result<Comment, CommentsError> {
        LockThread::new().execute(comment).await
    }

    async fn unlock_thread(&self, comment: &Comment) -> Result<Comment, CommentsError> {
        UnlockThread::new().execute(comment).await
    }

    async fn is_thread_locked(&self, comment: &Comment) -> Result<bool, CommentsError> {
        ancestry::thread_locked(comment).await
    }

    async fn blocklisted(&self, body: &str) -> Result<bool, CommentsError> {
        Ok(Blocklist::current()?.matches(crate::actions::validate::php_trim(body)))
    }

    async fn transfer(&self, from: &ModelRef, to: &ModelRef) -> Result<u64, CommentsError> {
        TransferComments::new().execute(from, to).await
    }
}
