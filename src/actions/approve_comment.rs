use laravel::model::update;

use crate::actions::notify_comment_mentions::NotifyCommentMentions;
use crate::enums::CommentStatus;
use crate::error::CommentsError;
use crate::events::CommentApproved;
use crate::models::Comment;
use crate::support::authorizer::{Ability, authorize};

/// Approves a comment (the PHP `ApproveCommentAction`), then notifies its mentions nobody was
/// notified of yet. The policy's `moderate` is asked. Dispatches [`CommentApproved`].
#[derive(Debug, Clone, Copy, Default)]
pub struct ApproveComment;

impl ApproveComment {
    /// The action.
    #[must_use]
    pub fn new() -> Self {
        Self
    }

    /// Approves `comment`; the comment as saved.
    ///
    /// # Errors
    ///
    /// [`CommentsError::Unauthorized`], or a database error.
    pub async fn execute(&self, comment: &Comment) -> Result<Comment, CommentsError> {
        authorize(Ability::Moderate(comment)).await?;
        let mut saved = comment.clone();
        update!(saved {
            status: CommentStatus::Approved
        })
        .await?;
        CommentApproved { comment: saved.clone() }.dispatch().await?;
        NotifyCommentMentions.execute(&saved).await?;
        Ok(saved)
    }
}
