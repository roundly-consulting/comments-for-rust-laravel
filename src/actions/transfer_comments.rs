use laravel::db::{self, col, values};
use package_toolkit_for_rust_laravel::reference::ModelRef;

use crate::actions::transaction;
use crate::error::CommentsError;
use crate::events::CommentsTransferred;
use crate::support::authorizer::{Ability, authorize};
use crate::support::{ancestry, keys};

/// Moves every comment of one subject onto another (the PHP `TransferCommentsAction`): roots,
/// replies, held and deleted ones, in one statement that leaves `updated_at` alone (a move isn't
/// an edit). Refuses the same subject and a locked target; the policy's `create` is asked of the
/// target. Dispatches [`CommentsTransferred`], also when nothing moved.
#[derive(Debug, Clone, Copy, Default)]
pub struct TransferComments;

impl TransferComments {
    /// The action.
    #[must_use]
    pub fn new() -> Self {
        Self
    }

    /// Moves `from`'s comments onto `to`; how many moved.
    ///
    /// # Errors
    ///
    /// [`CommentsError::TransferSameSubject`], [`Unauthorized`](CommentsError::Unauthorized),
    /// [`Locked`](CommentsError::Locked), [`UnsupportedKey`](CommentsError::UnsupportedKey), or a
    /// database error.
    pub async fn execute(&self, from: &ModelRef, to: &ModelRef) -> Result<u64, CommentsError> {
        let (from, to) = (keys::normalised(from)?, keys::normalised(to)?);
        let (from_id, to_id) = (keys::key_of(&from)?, keys::key_of(&to)?);
        if from.kind == to.kind && from_id == to_id {
            return Err(CommentsError::TransferSameSubject);
        }
        authorize(Ability::Create(&to)).await?;
        let (from_kind, to_kind) = (from.kind.clone(), to.kind.clone());
        let count = transaction(async move || {
            if ancestry::subject_locked(&to_kind, to_id).await? {
                return Err(CommentsError::Locked);
            }
            Ok(db::table("comments")
                .filter(col("commentable_type").eq(from_kind.as_str()) & col("commentable_id").eq(from_id))
                .update(values! { commentable_type: to_kind.as_str(), commentable_id: to_id })
                .await?)
        })
        .await?;
        CommentsTransferred { from, to, count }.dispatch().await?;
        Ok(count)
    }
}
