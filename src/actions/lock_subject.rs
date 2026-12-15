use laravel::model::create;
use package_toolkit_for_rust_laravel::reference::ModelRef;

use crate::error::CommentsError;
use crate::models::CommentLock;
use crate::support::authorizer::{Ability, authorize};
use crate::support::keys;

/// Locks a subject against new and edited comments (the PHP `LockSubjectAction`); idempotent. The
/// policy's `lock` is asked.
#[derive(Debug, Clone, Copy, Default)]
pub struct LockSubject;

impl LockSubject {
    /// The action.
    #[must_use]
    pub fn new() -> Self {
        Self
    }

    /// Locks `subject`; its lock row.
    ///
    /// # Errors
    ///
    /// [`CommentsError::Unauthorized`], [`UnsupportedKey`](CommentsError::UnsupportedKey), or a
    /// database error.
    pub async fn execute(&self, subject: &ModelRef) -> Result<CommentLock, CommentsError> {
        let subject = keys::normalised(subject)?;
        let id = keys::key_of(&subject)?;
        authorize(Ability::Lock(&subject)).await?;
        // The framework's find-or-create: on a unique violation (a concurrent lock won) it
        // returns the winner, with a savepoint inside a caller's transaction (PostgreSQL aborts
        // the transaction on a failed insert) and a locking read (MySQL's snapshot predates the
        // winner).
        CommentLock::first_or_create(
            CommentLock::lockable_type.eq(subject.kind.clone()) & CommentLock::lockable_id.eq(id),
            create!(CommentLock {
                lockable_type: subject.kind.clone(),
                lockable_id: id,
            }),
        )
        .await
        .map_err(CommentsError::lift)
    }
}
