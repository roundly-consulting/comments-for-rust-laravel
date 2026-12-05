use laravel::model::update;
use laravel::time::Timestamp;

use crate::error::CommentsError;
use crate::events::CommentThreadUnlocked;
use crate::models::Comment;
use crate::support::authorizer::{Ability, authorize};

/// Unlocks the thread under a comment (the PHP `UnlockThreadAction`). The policy's `unlock` is
/// asked. Dispatches [`CommentThreadUnlocked`] unless it wasn't locked.
#[derive(Debug, Clone, Copy, Default)]
pub struct UnlockThread;

impl UnlockThread {
    /// The action.
    #[must_use]
    pub fn new() -> Self {
        Self
    }

    /// Unlocks `comment`'s thread; the comment as saved.
    ///
    /// # Errors
    ///
    /// [`CommentsError::Unauthorized`], or a database error.
    pub async fn execute(&self, comment: &Comment) -> Result<Comment, CommentsError> {
        authorize(Ability::Unlock(&comment.model_ref())).await?;
        let mut saved = comment.clone();
        if !saved.is_locked() {
            return Ok(saved);
        }
        update!(saved {
            locked_at: None::<Timestamp>
        })
        .await?;
        CommentThreadUnlocked { comment: saved.clone() }.dispatch().await?;
        Ok(saved)
    }
}
