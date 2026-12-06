//! The policy check (the PHP `CommentAuthorizer`): only while `COMMENTS_AUTHORIZATION` is on.

use likes_for_rust_laravel::{ContextActor, ResolveActor};
use package_toolkit_for_rust_laravel::reference::ModelRef;

use crate::config::CommentsConfig;
use crate::contracts::CommentPolicy;
use crate::error::CommentsError;
use crate::models::Comment;

/// An ability and what it is asked about.
pub(crate) enum Ability<'a> {
    Create(&'a ModelRef),
    Update(&'a Comment),
    Delete(&'a Comment),
    Moderate(&'a Comment),
    Restore(&'a Comment),
    Lock(&'a ModelRef),
    Unlock(&'a ModelRef),
}

/// The acting model: the likes crate's bound [`ResolveActor`] (the one actor every roundly crate
/// reads), else the context's.
pub(crate) async fn actor() -> Result<Option<ModelRef>, CommentsError> {
    match package_toolkit_for_rust_laravel::app::resolve::<dyn ResolveActor>().await {
        Ok(resolver) => Ok(resolver.resolve().await?),
        Err(_) => Ok(ContextActor.resolve().await?),
    }
}

/// Asks the bound policy, while authorization is on.
///
/// # Errors
///
/// [`CommentsError::Unauthorized`] when it says no; [`CommentsError::InvalidConfiguration`]-class
/// framework error when no policy is bound.
pub(crate) async fn authorize(ability: Ability<'_>) -> Result<(), CommentsError> {
    if !CommentsConfig::current().authorization {
        return Ok(());
    }
    let policy = package_toolkit_for_rust_laravel::app::resolve::<dyn CommentPolicy>().await?;
    let user = actor().await?;
    let user = user.as_ref();
    let allowed = match ability {
        Ability::Create(commentable) => policy.create(user, commentable).await?,
        Ability::Update(comment) => policy.update(user, comment).await?,
        Ability::Delete(comment) => policy.delete(user, comment).await?,
        Ability::Moderate(comment) => policy.moderate(user, comment).await?,
        Ability::Restore(comment) => policy.restore(user, comment).await?,
        Ability::Lock(lockable) => policy.lock(user, lockable).await?,
        Ability::Unlock(lockable) => policy.unlock(user, lockable).await?,
    };
    if allowed {
        Ok(())
    } else {
        Err(CommentsError::Unauthorized)
    }
}
