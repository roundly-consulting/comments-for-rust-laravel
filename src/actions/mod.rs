//! The use cases, one struct each. The manager runs them; hosts may too.

mod approve_comment;
mod delete_comment;
mod hide_comment;
mod lock_subject;
mod lock_thread;
pub(crate) mod notify_comment_mentions;
mod restore_comment;
pub(crate) mod sync_comment_mentions;
mod transfer_comments;
mod unlock_subject;
mod unlock_thread;
mod update_comment;
pub(crate) mod validate;
mod write_comment;

use laravel::db;
use laravel::time::Timestamp;

pub use approve_comment::ApproveComment;
pub use delete_comment::DeleteComment;
pub use hide_comment::HideComment;
pub use lock_subject::LockSubject;
pub use lock_thread::LockThread;
pub use restore_comment::RestoreComment;
pub use transfer_comments::TransferComments;
pub use unlock_subject::UnlockSubject;
pub use unlock_thread::UnlockThread;
pub use update_comment::UpdateComment;
pub use write_comment::WriteComment;

use crate::error::{CommentsError, framework};

/// Runs `work` in a transaction (a savepoint inside the caller's).
pub(crate) async fn transaction<T>(work: impl AsyncFnOnce() -> Result<T, CommentsError>) -> Result<T, CommentsError> {
    db::transaction(async move |_tx| work().await.map_err(framework))
        .await
        .map_err(CommentsError::lift)
}

/// Now, truncated to the whole second (the PHP twin's `timestamp` columns).
pub(crate) fn now() -> Timestamp {
    let now = laravel::now().timestamp();
    Timestamp::from_second(now.as_second()).unwrap_or(now)
}
