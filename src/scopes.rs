//! Query pieces for host models (the PHP `HasComments::scopeWithCommentCounts`).
//!
//! ```ignore
//! use comments_for_rust_laravel::scopes;
//!
//! // Posts with their public comment count, most commented first.
//! let rows = db::table("posts").add_select([scopes::comment_count::<Post>().alias("comments_count")]);
//! let posts = Post::query().order_by(scopes::comment_count::<Post>().desc()).get().await?;
//! ```

use laravel::db::{self, Condition, Expr, col};
use laravel::model::Model;

/// The public comment count of the outer row of `M`: every live, visible and approved comment on
/// it, replies included, so a counter never reveals a hidden, pending or invisible one.
#[must_use]
pub fn comment_count<M: Model>() -> Expr {
    db::expr(
        db::table("comments")
            .select([col("*").count()])
            .filter(col("comments.commentable_type").eq(M::META.morph))
            .filter(col("comments.commentable_id").eq(col(format!("{}.{}", M::META.table, M::META.key.name()))))
            .filter(public()),
    )
}

/// Live, visible and approved comment rows.
pub(crate) fn public() -> Condition {
    col("comments.deleted_at").is_null()
        & col("comments.visible").eq(true)
        & col("comments.status").eq(crate::CommentStatus::Approved.as_str())
}

/// The public comment count of each of `subjects` in one query (the PHP `withCommentCounts()` on
/// a page of models); a subject without comments counts 0.
///
/// # Errors
///
/// [`CommentsError::UnsupportedKey`](crate::CommentsError::UnsupportedKey) for a key this build
/// doesn't store ([`HostKey`](crate::HostKey)), or a database error.
pub async fn comment_counts(
    subjects: &[package_toolkit_for_rust_laravel::reference::ModelRef],
) -> Result<std::collections::HashMap<package_toolkit_for_rust_laravel::reference::ModelRef, u64>, crate::CommentsError>
{
    let mut counts = std::collections::HashMap::new();
    let mut any = Vec::new();
    for subject in subjects {
        let id = crate::support::keys::key_of(subject)?;
        any.push(col("comments.commentable_type").eq(subject.kind.clone()) & col("comments.commentable_id").eq(id));
        counts.insert(subject.clone(), 0);
    }
    if any.is_empty() {
        return Ok(counts);
    }
    let rows: Vec<(String, crate::support::keys::HostKey, i64)> = db::table("comments")
        .select((
            "comments.commentable_type",
            "comments.commentable_id",
            col("*").count().alias("aggregate"),
        ))
        .filter(db::any(any))
        .filter(public())
        .group_by(["comments.commentable_type", "comments.commentable_id"])
        .get()
        .await?;
    for subject in subjects {
        let id = crate::support::keys::key_of(subject)?;
        if let Some((_, _, count)) = rows.iter().find(|(kind, key, _)| *kind == subject.kind && *key == id) {
            counts.insert(subject.clone(), u64::try_from(*count).unwrap_or(0));
        }
    }
    Ok(counts)
}
