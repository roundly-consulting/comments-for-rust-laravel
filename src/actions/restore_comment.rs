use laravel::model::update;
use laravel::time::Timestamp;

use crate::error::CommentsError;
use crate::models::Comment;
use crate::support::authorizer::{Ability, authorize};

/// Restores a deleted comment (the PHP `RestoreCommentAction`): clears `deleted_at`. The policy's
/// `restore` is asked. A live comment is left as it is.
#[derive(Debug, Clone, Copy, Default)]
pub struct RestoreComment;

impl RestoreComment {
    /// The action.
    #[must_use]
    pub fn new() -> Self {
        Self
    }

    /// Restores `comment`; the comment as saved.
    ///
    /// # Errors
    ///
    /// [`CommentsError::Unauthorized`], or a database error.
    pub async fn execute(&self, comment: &Comment) -> Result<Comment, CommentsError> {
        authorize(Ability::Restore(comment)).await?;
        let mut saved = comment.clone();
        update!(saved {
            deleted_at: None::<Timestamp>
        })
        .await?;
        Ok(saved)
    }
}
