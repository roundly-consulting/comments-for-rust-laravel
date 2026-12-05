use crate::actions::now;
use crate::error::CommentsError;
use crate::events::CommentMentioned;
use crate::models::{Comment, CommentMention};

/// Notifies a comment's resolved mentions (the PHP `NotifyCommentMentionsAction`): only while it is
/// approved, each person once. A mention is claimed by a conditional update, so two concurrent
/// approvals notify it once; a person mentioned twice (directly and through a group) is stamped
/// on both rows but notified once.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct NotifyCommentMentions;

impl NotifyCommentMentions {
    /// Notifies `comment`'s mentions nobody was notified of yet.
    pub(crate) async fn execute(&self, comment: &Comment) -> Result<(), CommentsError> {
        if !comment.is_approved() {
            return Ok(());
        }
        let mentions = CommentMention::query()
            .filter(CommentMention::comment_id.eq(comment.id) & CommentMention::mentionable_id.is_not_null())
            .order_by(CommentMention::id.asc())
            .get()
            .await?;
        let mut notified: Vec<Option<String>> = mentions
            .iter()
            .filter(|mention| mention.notified_at.is_some())
            .map(CommentMention::mentioned_identity)
            .collect();
        for mut mention in mentions {
            if mention.notified_at.is_some() {
                continue;
            }
            let identity = mention.mentioned_identity();
            let already = notified.contains(&identity);
            notified.push(identity);
            let stamp = now();
            let claimed = CommentMention::query()
                .filter(CommentMention::id.eq(mention.id) & CommentMention::notified_at.is_null())
                .update()
                .notified_at(Some(stamp))
                .await?
                == 1;
            if claimed {
                mention.notified_at = Some(stamp);
                if !already {
                    CommentMentioned { mention }.dispatch().await?;
                }
            }
        }
        Ok(())
    }
}
