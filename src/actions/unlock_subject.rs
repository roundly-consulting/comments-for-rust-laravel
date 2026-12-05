use package_toolkit_for_rust_laravel::reference::ModelRef;

use crate::error::CommentsError;
use crate::models::CommentLock;
use crate::support::authorizer::{Ability, authorize};
use crate::support::keys;

/// Unlocks a subject (the PHP `UnlockSubjectAction`); idempotent. The policy's `unlock` is asked.
#[derive(Debug, Clone, Copy, Default)]
pub struct UnlockSubject;

impl UnlockSubject {
    /// The action.
    #[must_use]
    pub fn new() -> Self {
        Self
    }

    /// Unlocks `subject`.
    ///
    /// # Errors
    ///
    /// [`CommentsError::Unauthorized`], [`UnsupportedKey`](CommentsError::UnsupportedKey), or a
    /// database error.
    pub async fn execute(&self, subject: &ModelRef) -> Result<(), CommentsError> {
        let subject = keys::normalised(subject)?;
        let id = keys::key_of(&subject)?;
        authorize(Ability::Unlock(&subject)).await?;
        CommentLock::query()
            .filter(CommentLock::lockable_type.eq(subject.kind.clone()) & CommentLock::lockable_id.eq(id))
            .delete()
            .await?;
        Ok(())
    }
}
