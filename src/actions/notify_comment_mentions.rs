use laravel::db::{self, values};

use crate::actions::now;
use crate::error::CommentsError;
use crate::events::CommentMentioned;
use crate::models::{Comment, CommentMention};

/// Who a comment has notified: one row per comment and person, kept when an edit drops the mention.
pub(crate) const NOTIFICATIONS: &str = "comment_mention_notifications";

/// Notifies a comment's resolved mentions (the PHP `NotifyCommentMentionsAction`): only while it is
/// approved, each person once for the comment's whole life. A mention is claimed by a conditional
/// update, and the person is recorded in `comment_mention_notifications`, whose unique index only
/// one insert wins. So two concurrent approvals notify once, a person mentioned twice (directly and
/// through a group) is stamped on both rows but notified once, and an edit that removes a mention
/// and a later edit that adds it back never notify again.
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
        for mut mention in mentions {
            if mention.notified_at.is_some() {
                continue;
            }
            let stamp = now();
            let claimed = CommentMention::query()
                .filter(CommentMention::id.eq(mention.id) & CommentMention::notified_at.is_null())
                .update()
                .notified_at(Some(stamp))
                .await?
                == 1;
            if !claimed {
                continue;
            }
            mention.notified_at = Some(stamp);
            if record(&mention).await? {
                CommentMentioned { mention }.dispatch().await?;
            }
        }
        Ok(())
    }
}

/// Records that the comment notified the mentioned person: true when no row (of this or an earlier
/// mention of the same person) had recorded it yet.
async fn record(mention: &CommentMention) -> Result<bool, CommentsError> {
    let (Some(kind), Some(id), Some(at)) = (&mention.mentionable_type, &mention.mentionable_id, mention.notified_at)
    else {
        return Ok(false);
    };
    let row = values! {
        comment_id: mention.comment_id,
        mentionable_type: kind.as_str(),
        mentionable_id: *id,
        notified_at: at,
    };
    Ok(db::table(NOTIFICATIONS).insert_or_ignore(row).await? == 1)
}
