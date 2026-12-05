use laravel::model::update;

use crate::actions::now;
use crate::error::CommentsError;
use crate::events::CommentDeleted;
use crate::models::Comment;
use crate::support::authorizer::{Ability, authorize};

/// Deletes a comment softly (the PHP `DeleteCommentAction`): stamps `deleted_at`, keeps the row,
/// its replies, mentions, revisions, likes, reports and attachments. The policy's `delete` is
/// asked. Dispatches [`CommentDeleted`].
#[derive(Debug, Clone, Copy, Default)]
pub struct DeleteComment;

impl DeleteComment {
    /// The action.
    #[must_use]
    pub fn new() -> Self {
        Self
    }

    /// Trashes `comment`; the comment as saved.
    ///
    /// # Errors
    ///
    /// [`CommentsError::Unauthorized`], or a database error.
    pub async fn execute(&self, comment: &Comment) -> Result<Comment, CommentsError> {
        authorize(Ability::Delete(comment)).await?;
        let mut saved = comment.clone();
        update!(saved {
            deleted_at: Some(now())
        })
        .await?;
        CommentDeleted { comment: saved.clone() }.dispatch().await?;
        Ok(saved)
    }
}
