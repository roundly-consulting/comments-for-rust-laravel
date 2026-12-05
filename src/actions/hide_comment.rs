use laravel::model::update;

use crate::enums::CommentStatus;
use crate::error::CommentsError;
use crate::events::CommentHidden;
use crate::models::Comment;
use crate::support::authorizer::{Ability, authorize};

/// Hides a comment (the PHP `HideCommentAction`). The policy's `moderate` is asked. Dispatches
/// [`CommentHidden`].
#[derive(Debug, Clone, Copy, Default)]
pub struct HideComment;

impl HideComment {
    /// The action.
    #[must_use]
    pub fn new() -> Self {
        Self
    }

    /// Hides `comment`; the comment as saved.
    ///
    /// # Errors
    ///
    /// [`CommentsError::Unauthorized`], or a database error.
    pub async fn execute(&self, comment: &Comment) -> Result<Comment, CommentsError> {
        authorize(Ability::Moderate(comment)).await?;
        let mut saved = comment.clone();
        update!(saved {
            status: CommentStatus::Hidden
        })
        .await?;
        CommentHidden { comment: saved.clone() }.dispatch().await?;
        Ok(saved)
    }
}
