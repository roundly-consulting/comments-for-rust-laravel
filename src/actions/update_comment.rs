use laravel::model::{create, update};

use crate::actions::sync_comment_mentions::SyncCommentMentions;
use crate::actions::{transaction, validate};
use crate::config::CommentsConfig;
use crate::data;
use crate::enums::CommentStatus;
use crate::error::CommentsError;
use crate::events::CommentUpdated;
use crate::models::{Comment, CommentRevision};
use crate::support::authorizer::{Ability, authorize};
use crate::support::blocklist::Blocklist;
use crate::support::{ancestry, keys};

/// Edits a comment's body (the PHP `UpdateCommentAction`).
///
/// The policy's `update` is asked; a comment in a locked thread or on a locked subject is frozen;
/// the body is checked like a new one, and the blocklist only ever tightens the status (a
/// blocklisted edit of an approved comment holds it, a clean edit never lifts a held one). With
/// `COMMENTS_EDIT_HISTORY` on, the replaced body is kept as the next revision, under a row lock
/// so concurrent edits each land in the history, in order; an edit that leaves the body as it is
/// records none. Then the `@mentions` are synced. Dispatches [`CommentUpdated`].
#[derive(Debug, Clone, Copy, Default)]
pub struct UpdateComment;

/// The status after an edit: held at `hidden`, or at `pending` when it was approved; else kept.
fn status_after_edit(current: CommentStatus, held: Option<CommentStatus>) -> CommentStatus {
    match held {
        Some(CommentStatus::Hidden) => CommentStatus::Hidden,
        Some(CommentStatus::Pending) if current == CommentStatus::Approved => CommentStatus::Pending,
        _ => current,
    }
}

impl UpdateComment {
    /// The action.
    #[must_use]
    pub fn new() -> Self {
        Self
    }

    /// Applies `input`; the comment as saved.
    ///
    /// # Errors
    ///
    /// [`CommentsError::Unauthorized`], [`Locked`](CommentsError::Locked),
    /// [`EmptyBody`](CommentsError::EmptyBody), [`BodyTooLong`](CommentsError::BodyTooLong),
    /// [`Rejected`](CommentsError::Rejected), [`UnsupportedKey`](CommentsError::UnsupportedKey) for
    /// the editor, or a database error.
    pub async fn execute(&self, input: data::UpdateComment) -> Result<Comment, CommentsError> {
        let mut comment = input.comment;
        authorize(Ability::Update(&comment)).await?;
        if ancestry::thread_locked(&comment).await?
            || ancestry::subject_locked(&comment.commentable_type, comment.commentable_id).await?
        {
            return Err(CommentsError::Locked);
        }
        let body = validate::body(&input.body)?;
        let held = Blocklist::current()?.held_status(&body)?;
        let editor = input.editor.as_ref().map(keys::normalised).transpose()?;
        if CommentsConfig::current().edit_history {
            comment = transaction(async move || {
                let current = Comment::query()
                    .filter(Comment::id.eq(comment.id))
                    .lock_for_update()
                    .first()
                    .await?;
                if let Some(current) = current {
                    // Start from the committed row, so the save below writes the edit even when
                    // this copy was loaded before a concurrent edit changed it.
                    comment.comment.clone_from(&current.comment);
                    comment.status = current.status;
                    if current.comment != body {
                        let last: Option<i64> = CommentRevision::query()
                            .filter(CommentRevision::comment_id.eq(comment.id))
                            .max(CommentRevision::revision)
                            .await?;
                        let (editor_type, editor_id) = match &editor {
                            Some(editor) => (Some(editor.kind.clone()), Some(keys::key_of(editor)?)),
                            None => (None, None),
                        };
                        create!(CommentRevision {
                            comment_id: comment.id,
                            revision: last.unwrap_or(0) + 1,
                            body: current.comment.clone(),
                            editor_type,
                            editor_id,
                        })
                        .await?;
                    }
                }
                let status = status_after_edit(comment.status, held);
                update!(comment { comment: body, status }).await?;
                Ok(comment)
            })
            .await?;
        } else {
            let status = status_after_edit(comment.status, held);
            update!(comment { comment: body, status }).await?;
        }
        SyncCommentMentions.execute(&comment).await?;
        CommentUpdated {
            comment: comment.clone(),
        }
        .dispatch()
        .await?;
        Ok(comment)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_edit_only_tightens_the_status() {
        use CommentStatus::{Approved, Hidden, Pending};
        assert_eq!(status_after_edit(Approved, None), Approved);
        assert_eq!(status_after_edit(Approved, Some(Pending)), Pending);
        assert_eq!(status_after_edit(Hidden, Some(Pending)), Hidden);
        assert_eq!(status_after_edit(Pending, Some(Hidden)), Hidden);
        assert_eq!(status_after_edit(Pending, None), Pending);
    }
}
