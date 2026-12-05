use laravel::model::update;

use crate::actions::now;
use crate::error::CommentsError;
use crate::events::CommentThreadLocked;
use crate::models::Comment;
use crate::support::authorizer::{Ability, authorize};

/// Locks the thread under a comment (the PHP `LockThreadAction`): no new replies anywhere below it,
/// no edits to it or any comment in it. The policy's `lock` is asked. Dispatches
/// [`CommentThreadLocked`] unless it was locked already.
#[derive(Debug, Clone, Copy, Default)]
pub struct LockThread;

impl LockThread {
    /// The action.
    #[must_use]
    pub fn new() -> Self {
        Self
    }

    /// Locks `comment`'s thread; the comment as saved.
    ///
    /// # Errors
    ///
    /// [`CommentsError::Unauthorized`], or a database error.
    pub async fn execute(&self, comment: &Comment) -> Result<Comment, CommentsError> {
        authorize(Ability::Lock(&comment.model_ref())).await?;
        let mut saved = comment.clone();
        if saved.is_locked() {
            return Ok(saved);
        }
        update!(saved { locked_at: Some(now()) }).await?;
        CommentThreadLocked { comment: saved.clone() }.dispatch().await?;
        Ok(saved)
    }
}
