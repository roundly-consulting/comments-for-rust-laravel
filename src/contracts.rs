//! The host's seams: who may do what (the PHP `CommentPolicy` behind Laravel's Gate), who a
//! `@handle` mentions (the PHP `comments.mention_resolver`), and who is acting.

use package_toolkit_for_rust_laravel::async_trait;
use package_toolkit_for_rust_laravel::reference::ModelRef;

use crate::data::Mentioned;
use crate::models::Comment;

/// Who may write, edit, delete, moderate, restore and lock comments, asked before every write
/// while `COMMENTS_AUTHORIZATION` is on. Every ability allows by default: implement the ones you
/// restrict and bind the policy in `with_services`:
///
/// ```ignore
/// app.instance_as(Arc::new(MyCommentPolicy) as Arc<dyn CommentPolicy>);
/// ```
///
/// `user` is the acting model ([`set_actor`](crate::set_actor) in your auth middleware), `None`
/// for a guest. With authorization on and no policy bound, the application refuses to boot.
#[async_trait]
pub trait CommentPolicy: Send + Sync {
    /// Whether `user` may comment on `commentable` (also asked of a transfer's target).
    async fn create(&self, user: Option<&ModelRef>, commentable: &ModelRef) -> laravel::Result<bool> {
        let _ = (user, commentable);
        Ok(true)
    }

    /// Whether `user` may edit `comment`.
    async fn update(&self, user: Option<&ModelRef>, comment: &Comment) -> laravel::Result<bool> {
        let _ = (user, comment);
        Ok(true)
    }

    /// Whether `user` may delete `comment`.
    async fn delete(&self, user: Option<&ModelRef>, comment: &Comment) -> laravel::Result<bool> {
        let _ = (user, comment);
        Ok(true)
    }

    /// Whether `user` may approve or hide `comment`.
    async fn moderate(&self, user: Option<&ModelRef>, comment: &Comment) -> laravel::Result<bool> {
        let _ = (user, comment);
        Ok(true)
    }

    /// Whether `user` may restore `comment`.
    async fn restore(&self, user: Option<&ModelRef>, comment: &Comment) -> laravel::Result<bool> {
        let _ = (user, comment);
        Ok(true)
    }

    /// Whether `user` may lock `lockable`: a subject, or a comment's thread.
    async fn lock(&self, user: Option<&ModelRef>, lockable: &ModelRef) -> laravel::Result<bool> {
        let _ = (user, lockable);
        Ok(true)
    }

    /// Whether `user` may unlock `lockable`: a subject, or a comment's thread.
    async fn unlock(&self, user: Option<&ModelRef>, lockable: &ModelRef) -> laravel::Result<bool> {
        let _ = (user, lockable);
        Ok(true)
    }
}

/// Resolves a parsed `@handle` (the PHP `comments.mention_resolver`): to one model, to a group
/// whose members are each mentioned once, or to nobody. Handles are always stored; a resolved
/// one is linked, and the model is notified once the comment is approved. Bind yours in
/// `with_services`; the bundled one resolves nobody.
#[async_trait]
pub trait MentionResolver: Send + Sync {
    /// Who `handle` (without the `@`) mentions.
    async fn resolve(&self, handle: &str) -> laravel::Result<Mentioned>;
}

/// The bundled resolver: every handle is stored raw, linked to no one.
#[derive(Debug, Clone, Copy, Default)]
pub struct NoMentions;

#[async_trait]
impl MentionResolver for NoMentions {
    async fn resolve(&self, _handle: &str) -> laravel::Result<Mentioned> {
        Ok(Mentioned::Nobody)
    }
}
