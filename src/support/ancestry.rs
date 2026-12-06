//! Thread walks (the PHP `CommentAncestry` and `CommentLocks`): every `parent_id` link counts,
//! deleted ancestors included, so deleting a comment mid-thread neither makes room below it nor
//! unlocks what sits under it. A missing parent or a cycle in corrupt data ends the walk.

use crate::error::CommentsError;
use crate::models::{Comment, CommentLock};

/// The parent of `comment`, deleted or not; `None` for a root or a removed parent.
pub(crate) async fn parent_of(comment: &Comment) -> Result<Option<Comment>, CommentsError> {
    comment.parent().await
}

/// How deep `comment` sits: a root is 1, its reply 2, and so on.
pub(crate) async fn depth_of(comment: &Comment) -> Result<usize, CommentsError> {
    let mut depth = 1;
    let mut seen = vec![comment.id];
    let mut current = comment.clone();
    while current.parent_id.is_some() {
        depth += 1;
        let Some(parent) = parent_of(&current).await? else {
            break;
        };
        if seen.contains(&parent.id) {
            break;
        }
        seen.push(parent.id);
        current = parent;
    }
    Ok(depth)
}

/// Whether `comment` sits in a locked thread: it, or an ancestor, carries a thread lock.
pub(crate) async fn thread_locked(comment: &Comment) -> Result<bool, CommentsError> {
    let mut seen = Vec::new();
    let mut current = comment.clone();
    while !current.is_locked() {
        seen.push(current.id);
        let Some(parent) = parent_of(&current).await? else {
            return Ok(false);
        };
        if seen.contains(&parent.id) {
            return Ok(false);
        }
        current = parent;
    }
    Ok(true)
}

/// Whether the subject `kind`#`id` is locked against new and edited comments.
pub(crate) async fn subject_locked(kind: &str, id: crate::support::keys::HostKey) -> Result<bool, CommentsError> {
    Ok(CommentLock::query()
        .filter(CommentLock::lockable_type.eq(kind) & CommentLock::lockable_id.eq(id))
        .exists()
        .await?)
}
