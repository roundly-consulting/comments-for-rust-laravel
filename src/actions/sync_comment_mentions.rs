use std::collections::HashMap;

use laravel::db::{self, col};
use laravel::model::create;
use package_toolkit_for_rust_laravel::reference::ModelRef;

use crate::actions::notify_comment_mentions::{NOTIFICATIONS, NotifyCommentMentions};
use crate::actions::now;
use crate::contracts::{MentionResolver, NoMentions};
use crate::data::Mentioned;
use crate::error::CommentsError;
use crate::models::{Comment, CommentMention};
use crate::support::{keys, mentions};

/// Syncs a comment's stored mentions with its body (the PHP `SyncCommentMentionsAction`): rows for
/// handles still present stay as they are, rows for dropped handles go, new handles are stored
/// and resolved (a group once per member, the author left out). A person the comment already
/// notified (under another handle, or before an edit dropped the mention) is stored as notified.
/// Then the mentions are notified.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct SyncCommentMentions;

/// Who each handle mentions, resolved ahead of a write.
pub(crate) type Resolved = HashMap<String, Vec<Option<ModelRef>>>;

impl SyncCommentMentions {
    /// Resolves every handle in `body`, written by `author` (its `type|id` identity), before the
    /// comment is stored: a resolver that fails then leaves nothing behind.
    pub(crate) async fn resolve(&self, body: &str, author: Option<&String>) -> Result<Resolved, CommentsError> {
        let mut resolved = Resolved::new();
        for handle in mentions::handles(body) {
            let found = targets(&handle, author).await?;
            resolved.insert(handle, found);
        }
        Ok(resolved)
    }

    /// Syncs `comment`'s mentions.
    pub(crate) async fn execute(&self, comment: &Comment) -> Result<(), CommentsError> {
        self.execute_resolved(comment, Resolved::new()).await
    }

    /// Syncs `comment`'s mentions, taking a new handle's targets from `resolved` when it holds them.
    pub(crate) async fn execute_resolved(
        &self,
        comment: &Comment,
        mut resolved: Resolved,
    ) -> Result<(), CommentsError> {
        let author = keys::identity(comment.actor_type.as_ref(), comment.actor_id.as_ref());
        let existing = comment.mentions().await?;
        // Everyone the comment ever notified, under any handle and also when an edit dropped their
        // mention: a new row for one of them is stored as already notified.
        let notified: Vec<String> = db::table(NOTIFICATIONS)
            .select(["mentionable_type", "mentionable_id"])
            .filter(col("comment_id").eq(comment.id))
            .get::<(String, keys::HostKey)>()
            .await?
            .into_iter()
            .filter_map(|(kind, id)| keys::identity(Some(&kind), Some(&id)))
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
            let found = match resolved.remove(handle) {
                Some(found) => found,
                None => targets(handle, author.as_ref()).await?,
            };
            for target in found {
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

/// Who `handle` mentions: the resolved model, a group's members (each once, the author and any
/// key this build can't store left out), or `[None]`, the raw handle linked to no one.
async fn targets(handle: &str, author: Option<&String>) -> Result<Vec<Option<ModelRef>>, CommentsError> {
    let resolved = match package_toolkit_for_rust_laravel::app::resolve::<dyn MentionResolver>().await {
        Ok(resolver) => resolver.resolve(handle).await?,
        Err(_) => NoMentions.resolve(handle).await?,
    };
    match resolved {
        Mentioned::Nobody => Ok(vec![None]),
        // A model whose key this build can't store is no one the columns can name: the raw
        // handle, as a group member of that kind is skipped (the PHP `is_scalar` check).
        Mentioned::Model(model) => Ok(vec![keys::normalised(&model).ok()]),
        Mentioned::Group(members) => {
            let mut seen: Vec<String> = Vec::new();
            let mut targets = Vec::new();
            for member in members {
                let Ok(id) = keys::key_of(&member) else {
                    continue;
                };
                let member = ModelRef::new(member.kind.clone(), keys::to_ref(&id));
                let Some(identity) = keys::identity(Some(&member.kind), Some(&id)) else {
                    continue;
                };
                if author == Some(&identity) || seen.contains(&identity) {
                    continue;
                }
                seen.push(identity);
                targets.push(Some(member));
            }
            Ok(if targets.is_empty() { vec![None] } else { targets })
        }
    }
}
