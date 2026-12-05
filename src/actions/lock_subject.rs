use laravel::db;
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
        let existing = || {
            CommentLock::query()
                .filter(CommentLock::lockable_type.eq(subject.kind.clone()) & CommentLock::lockable_id.eq(id))
                .first()
        };
        if let Some(lock) = existing().await? {
            return Ok(lock);
        }
        match create!(CommentLock {
            lockable_type: subject.kind.clone(),
            lockable_id: id,
        })
        .await
        {
            Ok(lock) => Ok(lock),
            // A concurrent lock won the unique index: it is locked, which is what was asked.
            Err(error) if db::is_unique_violation(&error) => match existing().await? {
                Some(lock) => Ok(lock),
                None => Err(CommentsError::lift(error)),
            },
            Err(error) => Err(CommentsError::lift(error)),
        }
    }
}
