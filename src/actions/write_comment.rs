use laravel::model::create;

use crate::actions::sync_comment_mentions::SyncCommentMentions;
use crate::actions::{transaction, validate};
use crate::config::CommentsConfig;
use crate::data;
use crate::enums::CommentStatus;
use crate::error::CommentsError;
use crate::models::Comment;
use crate::support::authorizer::{Ability, authorize};
use crate::support::blocklist::Blocklist;
use crate::support::{ancestry, keys};

/// Writes a comment or a reply (the PHP `WriteCommentAction`).
///
/// In order: a reply's parent must sit on the same subject; the policy's `create` is asked; the
/// body is trimmed and checked; a reply may not sit deeper than `COMMENTS_MAX_DEPTH` (deleted
/// ancestors count); a locked thread or subject refuses it; the blocklist holds or rejects it,
/// otherwise it starts `pending` under `COMMENTS_REQUIRE_APPROVAL` and `approved` without. Then its
/// `@mentions` are resolved before the row is stored, stored in the same transaction as the row,
/// and notified once it is approved. Dispatches [`CommentCreated`](crate::events::CommentCreated).
#[derive(Debug, Clone, Copy, Default)]
pub struct WriteComment;

impl WriteComment {
    /// The action.
    #[must_use]
    pub fn new() -> Self {
        Self
    }

    /// Writes `input`; the stored comment.
    ///
    /// # Errors
    ///
    /// [`CommentsError::ForeignParent`], [`Unauthorized`](CommentsError::Unauthorized),
    /// [`EmptyBody`](CommentsError::EmptyBody), [`BodyTooLong`](CommentsError::BodyTooLong),
    /// [`MaxDepthExceeded`](CommentsError::MaxDepthExceeded), [`Locked`](CommentsError::Locked),
    /// [`Rejected`](CommentsError::Rejected), [`UnsupportedKey`](CommentsError::UnsupportedKey), or
    /// a database error.
    pub async fn execute(&self, input: data::WriteComment) -> Result<Comment, CommentsError> {
        let subject = keys::normalised(&input.commentable)?;
        let subject_id = keys::key_of(&subject)?;
        let author = input.author.as_ref().map(keys::normalised).transpose()?;
        // A reply joins its parent's subject: a parent from another subject is refused up front,
        // so the subject the policy sees is the one the row gets.
        if let Some(parent) = &input.parent
            && (parent.commentable_type != subject.kind || parent.commentable_id != subject_id)
        {
            return Err(CommentsError::ForeignParent);
        }
        authorize(Ability::Create(&subject)).await?;
        let body = validate::body(&input.body)?;
        let settings = CommentsConfig::current();
        if let Some(parent) = &input.parent {
            let max = settings.max_depth()?;
            if ancestry::depth_of(parent).await? + 1 > max {
                return Err(CommentsError::MaxDepthExceeded { max });
            }
            if ancestry::thread_locked(parent).await? {
                return Err(CommentsError::Locked);
            }
        }
        if ancestry::subject_locked(&subject.kind, subject_id).await? {
            return Err(CommentsError::Locked);
        }
        let default = if settings.require_approval {
            CommentStatus::Pending
        } else {
            CommentStatus::Approved
        };
        let status = Blocklist::current()?.held_status(&body)?.unwrap_or(default);
        let (actor_type, actor_id) = match &author {
            Some(author) => (Some(author.kind.clone()), Some(keys::key_of(author)?)),
            None => (None, None),
        };
        let meta = (!input.meta.is_empty()).then_some(input.meta);
        // Mentions resolve before the row is stored: a resolver error leaves no comment and fires
        // no `CommentCreated`.
        let author_identity = keys::identity(actor_type.as_ref(), actor_id.as_ref());
        let resolved = SyncCommentMentions.resolve(&body, author_identity.as_ref()).await?;
        let parent_id = input.parent.as_ref().map(|parent| parent.id);
        // One unit with the mention rows: a failed insert leaves no comment behind.
        transaction(async move || {
            let comment = create!(Comment {
                visible: input.visible,
                status,
                parent_id,
                actor_type,
                actor_id,
                commentable_type: subject.kind.clone(),
                commentable_id: subject_id,
                comment: body,
                meta,
            })
            .await?;
            SyncCommentMentions.execute_resolved(&comment, resolved).await?;
            Ok(comment)
        })
        .await
    }
}
