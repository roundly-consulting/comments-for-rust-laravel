use laravel::model::create;
use package_toolkit_for_rust_laravel::reference::ModelRef;

use crate::actions::notify_comment_mentions::NotifyCommentMentions;
use crate::actions::now;
use crate::contracts::{MentionResolver, NoMentions};
use crate::data::Mentioned;
use crate::error::CommentsError;
use crate::models::{Comment, CommentMention};
use crate::support::{keys, mentions};

/// Syncs a comment's stored mentions with its body (the PHP `SyncCommentMentionsAction`): rows for
/// handles still present stay as they are, rows for dropped handles go, new handles are stored
/// and resolved (a group once per member, the author left out). A person re-mentioned under
/// another handle keeps the notification they had. Then the mentions are notified.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct SyncCommentMentions;

impl SyncCommentMentions {
    /// Syncs `comment`'s mentions.
    pub(crate) async fn execute(&self, comment: &Comment) -> Result<(), CommentsError> {
        let existing = comment.mentions().await?;
        // Read before the dropped rows go: a person re-mentioned under another handle keeps the
        // notification they already had.
        let notified: Vec<String> = existing
            .iter()
            .filter(|mention| mention.notified_at.is_some())
            .filter_map(CommentMention::mentioned_identity)
            .collect();
        let handles = mentions::handles(&comment.comment);
        let dropped: Vec<i64> = existing
            .iter()
            .filter(|mention| !handles.contains(&mention.handle))
            .map(|mention| mention.id)
            .collect();
        if !dropped.is_empty() {
            CommentMention::query()
                .filter(CommentMention::comment_id.eq(comment.id) & CommentMention::id.is_in(dropped))
                .delete()
                .await?;
        }
        let stored: Vec<&String> = existing.iter().map(|mention| &mention.handle).collect();
        for handle in &handles {
            if stored.contains(&handle) {
                continue;
            }
            for target in targets(handle, comment).await? {
                let (mentionable_type, mentionable_id) = match &target {
                    Some(target) => (Some(target.kind.clone()), Some(keys::key_of(target)?)),
                    None => (None, None),
                };
                let identity = keys::identity(mentionable_type.as_ref(), mentionable_id.as_ref());
                let notified_at = identity.filter(|identity| notified.contains(identity)).map(|_| now());
                create!(CommentMention {
                    comment_id: comment.id,
                    handle: handle.clone(),
                    mentionable_type,
                    mentionable_id,
                    notified_at,
                })
                .await?;
            }
        }
        NotifyCommentMentions.execute(comment).await
    }
}

/// Who `handle` mentions: the resolved model, a group's members (each once, the author left
/// out), or `[None]`, the raw handle linked to no one.
async fn targets(handle: &str, comment: &Comment) -> Result<Vec<Option<ModelRef>>, CommentsError> {
    let resolved = match package_toolkit_for_rust_laravel::app::resolve::<dyn MentionResolver>().await {
        Ok(resolver) => resolver.resolve(handle).await?,
        Err(_) => NoMentions.resolve(handle).await?,
    };
    match resolved {
        Mentioned::Nobody => Ok(vec![None]),
        Mentioned::Model(model) => Ok(vec![Some(keys::normalised(&model)?)]),
        Mentioned::Group(members) => {
            let author = keys::identity(comment.actor_type.as_ref(), comment.actor_id.as_ref());
            let mut seen: Vec<String> = Vec::new();
            let mut targets = Vec::new();
            for member in members {
                let member = keys::normalised(&member)?;
                let identity = keys::identity(Some(&member.kind), Some(&keys::key_of(&member)?));
                let Some(identity) = identity else {
                    continue;
                };
                if author.as_ref() == Some(&identity) || seen.contains(&identity) {
                    continue;
                }
                seen.push(identity);
                targets.push(Some(member));
            }
            Ok(if targets.is_empty() { vec![None] } else { targets })
        }
    }
}
